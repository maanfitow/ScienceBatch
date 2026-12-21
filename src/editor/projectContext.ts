/**
 * Project file registry for Monaco Editor autocompletion.
 * Stores relative paths of all files in the current active project.
 */
let activeProjectFiles: string[] = [];

export function setProjectFiles(files: string[]): void {
  activeProjectFiles = files;
}

export function getProjectFiles(): string[] {
  return activeProjectFiles;
}

export function getProjectImages(): string[] {
  const imageExtensions = ['png', 'jpg', 'jpeg', 'svg', 'webp', 'pdf', 'gif'];
  return activeProjectFiles.filter((file) => {
    const ext = file.split('.').pop()?.toLowerCase();
    return ext && imageExtensions.includes(ext);
  });
}

export function getProjectBibFiles(): string[] {
  return activeProjectFiles.filter((file) => file.endsWith('.bib'));
}

export function getProjectClsFiles(): string[] {
  return activeProjectFiles.filter((file) => file.endsWith('.cls'));
}

export function getProjectStyFiles(): string[] {
  return activeProjectFiles.filter((file) => file.endsWith('.sty'));
}

export function getProjectSubfiles(engine: 'latex' | 'typst'): string[] {
  const ext = engine === 'typst' ? '.typ' : '.tex';
  return activeProjectFiles.filter((file) => file.endsWith(ext));
}

/**
 * Registry of custom macros extracted from project .cls, .sty, and secondary files.
 */
let projectCustomCommands = new Set<string>();

export function setProjectCustomCommands(commands: Set<string>): void {
  projectCustomCommands = commands;
}

export function getProjectCustomCommands(): Set<string> {
  return projectCustomCommands;
}

/**
 * Registry of BibTeX citation keys extracted from project `.bib` files and open `.bib` tabs.
 */
let projectBibKeys = new Set<string>();

export function setProjectBibKeys(keys: Set<string>): void {
  projectBibKeys = keys;
}

export function getProjectBibKeys(): Set<string> {
  return projectBibKeys;
}

/**
 * Extracts citation entry keys from BibTeX source text, ignoring `@comment`,
 * `@preamble`, and `@string` pseudo-entries.
 */
export function extractBibKeysFromSource(source: string): string[] {
  const discovered = new Set<string>();
  const bibRegex = /@([a-zA-Z]+)\s*\{\s*([^,\s}]+)/g;
  let match: RegExpExecArray | null;
  while ((match = bibRegex.exec(source)) !== null) {
    const entryType = match[1]?.toLowerCase();
    if (entryType === 'comment' || entryType === 'preamble' || entryType === 'string') {
      continue;
    }
    const key = match[2]?.trim();
    if (key) {
      discovered.add(key);
    }
  }
  return Array.from(discovered);
}

/**
 * Extracts macro names from LaTeX class (.cls), style (.sty), or source files.
 * Recognizes \newcommand, \renewcommand, \providecommand, \DeclareMathOperator,
 * \DeclareRobustCommand, LaTeX3 \(New|Renew|Provide|Declare)DocumentCommand,
 * \def, \let, \newif, \newcounter, and \newlength definitions.
 */
export function extractMacrosFromSource(source: string): string[] {
  const discovered = new Set<string>();

  // 1. \newcommand{\foo}, \providecommand{\foo}, \DeclareMathOperator{\foo}, \DeclareRobustCommand{\foo}, \NewDocumentCommand{\foo}
  const bracketRegex = /\\(?:(?:re)?newcommand|providecommand|DeclareMathOperator|DeclareRobustCommand|(?:New|Renew|Provide|Declare)DocumentCommand)\*?\s*\{?\\([a-zA-Z]+)\}?/g;
  let match: RegExpExecArray | null;
  while ((match = bracketRegex.exec(source)) !== null) {
    if (match[1]) discovered.add(match[1]);
  }

  // 2. \def\foo, \let\foo, \newcommand\foo, \providecommand\foo
  const defRegex = /\\(?:def|let|(?:(?:re)?newcommand|providecommand|DeclareRobustCommand)\*?)\s*\\([a-zA-Z]+)/g;
  while ((match = defRegex.exec(source)) !== null) {
    if (match[1]) discovered.add(match[1]);
  }

  // 3. \newif\iffoo -> defines \iffoo, \footrue, \foofalse
  const newifRegex = /\\newif\s*\\if([a-zA-Z]+)/g;
  while ((match = newifRegex.exec(source)) !== null) {
    if (match[1]) {
      discovered.add(`if${match[1]}`);
      discovered.add(`${match[1]}true`);
      discovered.add(`${match[1]}false`);
    }
  }

  // 4. \newcounter{name} -> defines \name and \thename
  const counterRegex = /\\newcounter\s*\{([a-zA-Z]+)\}/g;
  while ((match = counterRegex.exec(source)) !== null) {
    if (match[1]) {
      discovered.add(match[1]);
      discovered.add(`the${match[1]}`);
    }
  }

  // 5. \newlength{\name} -> defines \name
  const lengthRegex = /\\newlength\s*\{?\\([a-zA-Z]+)\}?/g;
  while ((match = lengthRegex.exec(source)) !== null) {
    if (match[1]) {
      discovered.add(match[1]);
    }
  }

  return Array.from(discovered);
}
