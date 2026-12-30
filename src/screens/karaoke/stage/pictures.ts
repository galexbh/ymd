import type { Performer } from "./characters";

/** A picture that is ready to be drawn. */
export async function picture(src: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = src;
  await image.decode();
  return image;
}

export const drawingOf = async (who: Performer) => picture(await who.drawing());
