/**
 * Recipe templates use `{name}` for parameters and `{{` / `}}` for literal
 * braces, the grammar `protocol::Recipe` validates and renders.
 */

/** Escape a literal command fragment so its braces stay literal. */
export function escapeTemplateLiteral(text: string): string {
  return text.replace(/\{/g, "{{").replace(/\}/g, "}}");
}

/** Display-only rendering: the daemon renders and shell-quotes for real. */
export function previewTemplate(template: string, values: Record<string, string>): string {
  return template.replace(/\{\{|\}\}|\{(\w+)\}/g, (match, key: string | undefined) => {
    if (key === undefined) return match[0];
    return values[key] ?? match;
  });
}

export interface TemplatePart {
  text: string;
  /** Set when this part is a parameter. */
  key?: string;
}

/** The template cut into literal text and parameters, in order. */
export function templateParts(template: string): TemplatePart[] {
  const parts: TemplatePart[] = [];
  const literal = (text: string) => {
    const last = parts.at(-1);
    if (last && last.key === undefined) last.text += text;
    else if (text) parts.push({ text });
  };
  let from = 0;
  for (const match of template.matchAll(/\{\{|\}\}|\{(\w+)\}/g)) {
    literal(template.slice(from, match.index));
    if (match[1] === undefined) literal(match[0][0]);
    else parts.push({ text: match[0], key: match[1] });
    from = match.index + match[0].length;
  }
  literal(template.slice(from));
  return parts;
}
