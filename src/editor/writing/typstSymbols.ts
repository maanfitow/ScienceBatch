import typstSymbolsJson from '../../../crates/sciencebatch-core/data/typst_symbols.json' with { type: 'json' };
import type { SymbolEntry, WritingCategory } from '../../types/writing';

export interface TypstSymbolEntry extends SymbolEntry {
  /** Verified built-in identifier in Typst's `sym` module. */
  nativeIdentifier: string;
  /** The literal source emitted in a math context. */
  insertionSyntax: string;
}

interface TypstSymbolSeed {
  nativeIdentifier: string;
  name: string;
  glyph: string;
  category: WritingCategory;
  aliases: string[];
}

export const TYPST_WRITING_SYMBOLS: TypstSymbolEntry[] = (typstSymbolsJson as TypstSymbolSeed[]).map(
  (item) => ({
    command: item.nativeIdentifier,
    nativeIdentifier: item.nativeIdentifier,
    insertionSyntax: item.nativeIdentifier,
    name: item.name,
    glyph: item.glyph,
    category: item.category,
    aliases: item.aliases,
    packages: [],
  }),
);

/** Search names, aliases, and native names, accepting Typst's optional symbol prefix. */
export function searchTypstSymbols(query: string, selectedCategory?: WritingCategory): TypstSymbolEntry[] {
  const needle = query.trim().toLocaleLowerCase().replace(/^(?:#?sym\.)/, '').replace(/^\\/, '');
  return TYPST_WRITING_SYMBOLS.filter((symbol) => {
    if (selectedCategory && symbol.category !== selectedCategory) return false;
    if (!needle) return true;
    return [symbol.name, symbol.nativeIdentifier, ...symbol.aliases]
      .some((value) => value.toLocaleLowerCase().replace(/^\\/, '').includes(needle));
  });
}
