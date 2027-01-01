//! The contract with the UI, written out as TypeScript: src/contract.ts. Everything in it comes from
//! here: the types from their `TS` derives, the events from `events.rs`, and the commands from their
//! functions, so what the UI passes and gets back is checked against what Rust takes and returns.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use buddy_gamestate::odds;
use buddy_link::{
    Breakdown, Builds, EmblemSplit, Explored, Filter, Finish, Fit, Levels, MAX_FILTERS, MAX_TERMS,
    MIN_TEAM, StatsOverview, THIN_COPIES, Table, Term, gamedata::GameData,
};
use buddy_planner::{
    BACK_FILL, BOARD_COLS, BOARD_ROWS, CODE_SLOTS, CollabPickArgs, DoneArgs, EditError,
    EditOutcome, FRONT_FILL, FlagColor, Hex, MAX_COPIES, MAX_NAME_CHARS, MAX_TABS, PLAN_SCHEMA,
    PlannerEditArgs, SnapshotOutcome,
};
use buddy_set::{Catalog, STAR_COUNTED};
use serde_json::{Value, json};
use syn::{
    Attribute, Expr, FnArg, GenericArgument, Item, ItemFn, Lit, Meta, Pat, PatType, PathArguments,
    Type,
};
use ts_rs::{Config, TS, TypeVisitor};

use crate::data::art::ArtManifest;
use crate::dev::perf::page_times::UiSpan;
use crate::events;
use crate::settings::{ServerSettings, Settings};

const HEADER: &str = "\
// What crosses between Rust and the UI. Written by src-tauri/src/contract.rs: change the Rust, then run
// `BLESS=1 cargo test -p tft-buddy contract`.
//
// The JSON is snake_case, enums with data are tagged with `kind`, and `None` is `null`. The Rust says
// more: what each variant of an enum means, and what the constants are for.
";

/// Each constant under its own name.
macro_rules! constants {
    ($($name:ident),* $(,)?) => { [$((stringify!($name), json!($name))),*] };
}

#[test]
fn the_ui_has_the_contract_as_it_is() {
    let mut contract = Contract::new();
    contract.types::<(
        (Settings, UiSpan, ArtManifest, Catalog, GameData),
        (PlannerEditArgs, EditOutcome, EditError, SnapshotOutcome),
        (Hex, CollabPickArgs, DoneArgs),
        (StatsOverview, Builds, Finish, Term, Levels, Explored),
        (Filter, Table, Fit, Breakdown, EmblemSplit),
    )>();
    events::declare(&mut contract);
    for file in sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
        contract.commands(&file);
    }
    for (name, value) in constants![
        PLAN_SCHEMA,
        BOARD_ROWS,
        BOARD_COLS,
        FRONT_FILL,
        BACK_FILL,
        MAX_COPIES,
        MAX_NAME_CHARS,
        MAX_TABS,
        CODE_SLOTS,
        MAX_FILTERS,
        MAX_TERMS,
        MIN_TEAM,
        THIN_COPIES,
        STAR_COUNTED,
    ] {
        contract.constant(name, value);
    }
    contract.constant("FLAG_COLORS", json!(FlagColor::ALL));
    contract.constant("LEVEL_BANDS", json!(Levels::EACH));
    let odds: Vec<_> = (1..).map_while(odds::at).collect();
    contract.constant("SHOP_ODDS", json!(odds));
    contract.constant("MIN_FPS", json!(Settings::MIN_FPS));
    contract.constant("MAX_FPS", json!(Settings::MAX_FPS));
    contract.constant("SERVER_OFF", json!(ServerSettings::OFF));

    let now = contract.write();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let path = repo.join("src/contract.ts");
    if std::env::var_os("BLESS").is_some() {
        fs::write(&path, &now).unwrap();
        let prettier = ["x", "prettier", "--write", "src/contract.ts"];
        let formatted = Command::new("bun")
            .args(prettier)
            .current_dir(repo)
            .status();
        assert!(
            formatted.unwrap().success(),
            "couldn't format src/contract.ts"
        );
    }
    let kept = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        said(&kept) == said(&now),
        "src/contract.ts is out of date: rerun with BLESS=1"
    );
}

/// What some TypeScript says, however Prettier lays it out.
fn said(typescript: &str) -> String {
    let layout = |c: char| c.is_whitespace() || ",;|()'\"".contains(c);
    typescript.replace(layout, "")
}

/// The contract as it's gathered, each part in TypeScript.
pub struct Contract {
    config: Config,
    types: BTreeMap<String, String>,
    commands: BTreeMap<String, String>,
    events: Vec<String>,
    constants: Vec<String>,
}

impl Contract {
    fn new() -> Self {
        Self {
            config: Config::new().with_large_int("number"),
            types: BTreeMap::new(),
            commands: BTreeMap::new(),
            events: Vec::new(),
            constants: Vec::new(),
        }
    }

    /// Declares every type `T` is made of.
    fn types<T: TS + 'static>(&mut self) {
        T::visit_generics(self);
        T::visit_dependencies(self);
    }

    pub fn event<T: TS + 'static>(&mut self, docs: &[&str], name: &str) {
        self.visit::<T>();
        let payload = T::name(&self.config);
        self.events
            .push(format!("{}'{name}': {payload};\n", comment(docs)));
    }

    fn constant(&mut self, name: &str, value: Value) {
        self.constants
            .push(format!("export const {name} = {value} as const;\n"));
    }

    /// Adds the commands declared in a source file.
    fn commands(&mut self, file: &Path) {
        for item in syn::parse_file(&fs::read_to_string(file).unwrap())
            .unwrap()
            .items
        {
            if let Item::Fn(f) = item
                && let Some(command) = f.attrs.iter().find(|a| is_command(a))
            {
                let name = f.sig.ident.to_string();
                self.commands.insert(name, signature(&f, command));
            }
        }
    }

    fn write(&self) -> String {
        let joined = |parts: &mut dyn Iterator<Item = &String>| parts.cloned().collect::<String>();
        let mut out = format!(
            "{HEADER}\n/** Every command, with what it takes and answers. */\n\
             export interface Commands {{\n{}}}\n\n\
             /** Every event, with what it carries. */\nexport interface Events {{\n{}}}\n\n",
            joined(&mut self.commands.values()),
            joined(&mut self.events.iter()),
        );
        out += &joined(&mut self.constants.iter());
        for declared in self.types.values() {
            out += "\n";
            out += declared;
        }
        shortened(&out)
    }
}

impl TypeVisitor for Contract {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        T::visit_generics(self);
        // Only a derived type has a file to go to, and so a declaration.
        if T::output_path().is_none() {
            return;
        }
        let docs = T::docs().unwrap_or_default();
        let declared = format!("{docs}export {}\n", T::decl(&self.config));
        let name = T::ident(&self.config);
        if let Some(same) = self.types.get(&name) {
            assert_eq!(*same, declared, "two types are called {name}");
            return;
        }
        self.types.insert(name, declared);
        T::visit_dependencies(self);
    }
}

fn sources(dir: &Path) -> BTreeSet<PathBuf> {
    let entries = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    entries
        .flat_map(|path| match path.is_dir() {
            true => sources(&path),
            false => BTreeSet::from([path]),
        })
        .collect()
}

fn is_command(attribute: &Attribute) -> bool {
    let path = attribute.path().segments.iter();
    path.map(|s| s.ident.to_string()).eq(["tauri", "command"])
}

/// A command as a method: `quit(): void;`.
fn signature(f: &ItemFn, command: &Attribute) -> String {
    let docs: Vec<String> = f.attrs.iter().filter_map(doc).collect();
    let docs: Vec<&str> = docs.iter().map(String::as_str).collect();
    let name = &f.sig.ident;
    let written = |ty| typescript(ty).unwrap_or_else(|| panic!("{name}: a type not known here"));
    let args = f.sig.inputs.iter().filter_map(|arg| match arg {
        FnArg::Typed(arg) if is_tauris(&arg.ty) => None,
        FnArg::Typed(PatType { pat, ty, .. }) => match &**pat {
            Pat::Ident(arg) => Some(format!("{}: {}", arg.ident, written(ty))),
            _ => panic!("{name}: an argument without a name"),
        },
        FnArg::Receiver(_) => unreachable!("{name} is no method"),
    });
    let args: Vec<String> = args.collect();
    assert!(
        args.iter().all(|a| !a.contains('_')) || matches!(command.meta, Meta::List(_)),
        "{name} needs rename_all = \"snake_case\", or Tauri wants its arguments in camelCase"
    );
    let args = match args.as_slice() {
        [] => String::new(),
        args => format!("args: {{ {} }}", args.join("; ")),
    };
    let answer = match &f.sig.output {
        syn::ReturnType::Default => "void".to_owned(),
        syn::ReturnType::Type(_, ty) => written(ty),
    };
    format!("{}{name}({args}): {answer};\n", comment(&docs))
}

fn doc(attribute: &Attribute) -> Option<String> {
    if let Meta::NameValue(meta) = &attribute.meta
        && meta.path.is_ident("doc")
        && let Expr::Lit(text) = &meta.value
        && let Lit::Str(text) = &text.lit
    {
        return Some(text.value());
    }
    None
}

/// Whether an argument of this type is one Tauri fills in itself.
fn is_tauris(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    let last = path.path.segments.last();
    last.is_some_and(|s| ["AppHandle", "State", "WebviewWindow"].contains(&&*s.ident.to_string()))
}

/// A type in a command's signature, if it's one known here. One of ours goes by its name.
fn typescript(ty: &Type) -> Option<String> {
    let Type::Path(path) = ty else {
        return matches!(ty, Type::Tuple(t) if t.elems.is_empty()).then(|| "void".to_owned());
    };
    let last = path.path.segments.last()?;
    let inner = || match &last.arguments {
        PathArguments::AngleBracketed(of) => of.args.iter().find_map(|arg| match arg {
            GenericArgument::Type(ty) => typescript(ty),
            _ => None,
        }),
        _ => None,
    };
    match last.ident.to_string().as_str() {
        "Arc" | "Result" | "CommandResult" => inner(),
        "Option" => Some(format!("{} | null", inner()?)),
        "Vec" => Some(format!("Array<{}>", inner()?)),
        "String" => Some("string".to_owned()),
        "bool" => Some("boolean".to_owned()),
        "f64" => Some("number".to_owned()),
        ours => Some(ours.to_owned()),
    }
}

fn comment(docs: &[&str]) -> String {
    match docs {
        [] => String::new(),
        lines => format!("/**\n *{}\n */\n", lines.join("\n *")),
    }
}

/// Puts each comment of one line on one line.
fn shortened(typescript: &str) -> String {
    let mut parts = typescript.split("/**\n *");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (text, rest) = part.split_once("\n */").unwrap();
        out += &match text.contains('\n') {
            true => format!("/**\n *{text}\n */{rest}"),
            false => format!("/**{text} */{rest}"),
        };
    }
    out
}
