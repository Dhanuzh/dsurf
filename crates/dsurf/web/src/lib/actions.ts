// Small DOM actions shared by the Svelte screens.

/** Puts one of dsurf's icons (icons.js) inside the element. */
export function icon(node: HTMLElement, arg: [string, string?]) {
  const draw = ([name, size]: [string, string?]) => node.replaceChildren(dsurfIcons.ic(name, size));
  draw(arg);
  return { update: draw };
}

/** Puts a space/profile glyph ("ph:name", an emoji or a letter) inside. */
export function glyph(node: HTMLElement, arg: [string, string?]) {
  const draw = ([value, size]: [string, string?]) => node.replaceChildren(dsurfIcons.glyph(value, size));
  draw(arg);
  return { update: draw };
}

/**
 * Settings search: the element shows only while its words match the query
 * (and is marked as a hit); with no query it always shows.
 */
export function words(node: HTMLElement, arg: [string, string]) {
  const apply = ([k, q]: [string, string]) => {
    const hit = !!q && k.toLowerCase().includes(q);
    node.hidden = !!q && !hit;
    node.classList.toggle("hit", hit);
  };
  apply(arg);
  return { update: apply };
}
