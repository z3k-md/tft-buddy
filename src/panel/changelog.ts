// CHANGELOG.md, read by Settings ("What's new") and by the release scripts (scripts/release.ts).

export interface Release {
  version: string;
  notes: string[];
}

/** The newest release in the changelog: its first `## <version>` and the `- ` lines under it. */
export function newest(changelog: string): Release | null {
  const [, section] = changelog.split(/^## /m, 2);
  if (!section) return null;
  const [version, ...lines] = section.split(/\r?\n/).map((l) => l.trim());
  const notes: string[] = [];
  for (const line of lines) {
    if (line.startsWith('- ')) notes.push(line.slice(2));
    else if (line && notes.length) notes[notes.length - 1] += ` ${line}`;
  }
  return { version, notes };
}
