//! What programs keep the GPU busy with, by the kind of its engines: drawing ("3d"), copying and
//! the rest, each of which runs beside the others. The driver counts it, as Task Manager shows it.
//! Off Windows there is none.
//!
//! Only the app's own processes are opened (docs/compliance.md). For all the others together there
//! is a count of the whole GPU, which opens none of them.

use std::collections::BTreeMap;

/// How long each kind of engine has been busy, in 100 ns. A kind with several engines counts each.
/// The name says which GPU when it isn't the first: "copy #2".
pub type Busy = BTreeMap<String, u64>;

pub use sys::Gpus;

#[cfg(windows)]
mod sys {
    use windows::Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2, D3DKMT_NODEMETADATA,
        D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS, D3DKMT_QUERYSTATISTICS_0,
        D3DKMT_QUERYSTATISTICS_ADAPTER, D3DKMT_QUERYSTATISTICS_NODE,
        D3DKMT_QUERYSTATISTICS_PROCESS_NODE, D3DKMT_QUERYSTATISTICS_QUERY_NODE, D3DKMTCloseAdapter,
        D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMTQueryStatistics, DXGK_ENGINE_TYPE_3D,
        DXGK_ENGINE_TYPE_COPY, DXGK_ENGINE_TYPE_VIDEO_DECODE, DXGK_ENGINE_TYPE_VIDEO_ENCODE,
        KMTQAITYPE_NODEMETADATA,
    };
    use windows::Win32::Foundation::{HANDLE, LUID, STATUS_INVALID_PARAMETER};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION};
    use windows::core::Owned;

    use super::Busy;

    /// One engine of one GPU.
    struct Engine {
        gpu: LUID,
        node: u32,
        kind: String,
    }

    /// The machine's GPUs, as they were when it was made.
    pub struct Gpus(Vec<Engine>);

    impl Gpus {
        /// `None` when there are none to ask.
        pub fn find() -> Option<Self> {
            let mut engines = Vec::new();
            let mut gpus = 0;
            for adapter in adapters() {
                let found = engines_of(&adapter, gpus);
                gpus += u32::from(!found.is_empty());
                engines.extend(found);
                let close = D3DKMT_CLOSEADAPTER {
                    hAdapter: adapter.hAdapter,
                };
                // SAFETY: the handle came with the list, for us to close.
                let _ = unsafe { D3DKMTCloseAdapter(&close) };
            }
            (!engines.is_empty()).then_some(Self(engines))
        }

        /// What everything on the machine has kept them busy with. `None` when one doesn't say.
        pub fn all(&self) -> Option<Busy> {
            self.sum(None)
        }

        /// What one process has, only for the app's own. `None` also once it's gone.
        pub fn process(&self, pid: u32) -> Option<Busy> {
            // SAFETY: closed by `Owned`.
            let process =
                unsafe { Owned::new(OpenProcess(PROCESS_QUERY_INFORMATION, false, pid).ok()?) };
            self.sum(Some(*process))
        }

        fn sum(&self, process: Option<HANDLE>) -> Option<Busy> {
            let mut busy = Busy::new();
            for e in &self.0 {
                *busy.entry(e.kind.clone()).or_default() += e.ran(process)?;
            }
            Some(busy)
        }
    }

    impl Engine {
        fn ran(&self, process: Option<HANDLE>) -> Option<u64> {
            let node = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: self.node };
            let mut ask = D3DKMT_QUERYSTATISTICS {
                Type: D3DKMT_QUERYSTATISTICS_NODE,
                AdapterLuid: self.gpu,
                Anonymous: D3DKMT_QUERYSTATISTICS_0 { QueryNode: node },
                ..Default::default()
            };
            if let Some(process) = process {
                ask.Type = D3DKMT_QUERYSTATISTICS_PROCESS_NODE;
                ask.hProcess = process;
            }
            // SAFETY: the answer goes into `ask`, which is ours, and its kind says which part of
            // the union holds it.
            let ran = unsafe {
                let asked = D3DKMTQueryStatistics(&raw mut ask);
                // It has never used this GPU.
                if process.is_some() && asked == STATUS_INVALID_PARAMETER {
                    return Some(0);
                }
                asked.ok().ok()?;
                match process {
                    Some(_) => ask.QueryResult.ProcessNodeInformation.RunningTime,
                    None => {
                        let all = ask.QueryResult.NodeInformation;
                        all.GlobalInformation.RunningTime
                    }
                }
            };
            u64::try_from(ran).ok()
        }
    }

    fn adapters() -> Vec<D3DKMT_ADAPTERINFO> {
        let mut list = D3DKMT_ENUMADAPTERS2::default();
        // SAFETY: with no array it only says how many there may be; then it fills ours, which has
        // room for that many.
        unsafe {
            if D3DKMTEnumAdapters2(&mut list).is_err() {
                return Vec::new();
            }
            let mut all = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize];
            list.pAdapters = all.as_mut_ptr();
            if D3DKMTEnumAdapters2(&mut list).is_err() {
                return Vec::new();
            }
            all.truncate(list.NumAdapters as usize);
            all
        }
    }

    /// The engines of the GPU found after `before` others. One that's off, or has no working driver,
    /// answers for none of them, and would leave every sum unknown.
    fn engines_of(adapter: &D3DKMT_ADAPTERINFO, before: u32) -> Vec<Engine> {
        let gpu = adapter.AdapterLuid;
        let mut ask = D3DKMT_QUERYSTATISTICS {
            Type: D3DKMT_QUERYSTATISTICS_ADAPTER,
            AdapterLuid: gpu,
            ..Default::default()
        };
        // SAFETY: as in `Engine::ran`.
        let nodes = unsafe {
            if D3DKMTQueryStatistics(&raw mut ask).is_err() {
                return Vec::new();
            }
            ask.QueryResult.AdapterInformation.NodeCount
        };
        let kind = |node| {
            let kind = kind_of(adapter.hAdapter, node)?;
            Some(match before {
                0 => kind.to_owned(),
                n => format!("{kind} #{}", n + 1),
            })
        };
        (0..nodes)
            .filter_map(|node| {
                let kind = kind(node)?;
                Some(Engine { gpu, node, kind })
            })
            .filter(|engine| engine.ran(None).is_some())
            .collect()
    }

    /// `None` for an engine the driver says nothing of, as those of a GPU that isn't one.
    fn kind_of(adapter: u32, node: u32) -> Option<&'static str> {
        let mut about = D3DKMT_NODEMETADATA {
            NodeOrdinalAndAdapterIndex: node,
            ..Default::default()
        };
        let mut ask = D3DKMT_QUERYADAPTERINFO {
            hAdapter: adapter,
            Type: KMTQAITYPE_NODEMETADATA,
            pPrivateDriverData: (&raw mut about).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_NODEMETADATA>() as u32,
        };
        // SAFETY: the answer goes into `about`, of the size given.
        unsafe { D3DKMTQueryAdapterInfo(&mut ask) }.ok().ok()?;
        let kind = about.NodeData.EngineType;
        Some(match kind {
            DXGK_ENGINE_TYPE_3D => "3d",
            DXGK_ENGINE_TYPE_COPY => "copy",
            DXGK_ENGINE_TYPE_VIDEO_DECODE | DXGK_ENGINE_TYPE_VIDEO_ENCODE => "video",
            _ => "other",
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_process_has_no_more_than_the_whole_gpu() {
            // A machine without one has nothing to say.
            let Some(gpus) = Gpus::find() else {
                return;
            };
            let own = gpus.process(std::process::id()).expect("this process");
            let all = gpus.all().expect("the GPUs' engines");
            assert!(own.keys().eq(all.keys()), "{own:?} of {all:?}");
            assert!(own.iter().all(|(engine, busy)| *busy <= all[engine]));
            assert!(gpus.process(0).is_none(), "one that can't be opened");
        }

        #[test]
        fn an_engine_that_doesnt_answer_isnt_idle() {
            let Some(mut gpus) = Gpus::find() else {
                return;
            };
            gpus.0[0].node = u32::MAX;
            assert_eq!(gpus.all(), None);
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::Busy;

    pub struct Gpus;

    impl Gpus {
        pub fn find() -> Option<Self> {
            None
        }

        pub fn all(&self) -> Option<Busy> {
            None
        }

        pub fn process(&self, _pid: u32) -> Option<Busy> {
            None
        }
    }
}
