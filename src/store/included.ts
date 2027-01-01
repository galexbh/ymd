// The drawings that come with Karaoke. They are inside its program, and not in ymd, so whoever does not
// sing does not download them. Where the pieces are in them is here, in `assets/stage`.
import { api } from "../ipc/commands";
import type { IncludedArt } from "../ipc/types";

const asked = new Map<IncludedArt, Promise<string>>();

/** The address of one of them. It is asked for once, and stays. */
export function includedArt(art: IncludedArt): Promise<string> {
  const known = asked.get(art);
  if (known) return known;
  const address = api
    .karaokeIncluded(art)
    .then((file) => URL.createObjectURL(new Blob([file], { type: "image/webp" })));
  asked.set(art, address);
  // One that could not be read is asked for again the next time.
  address.catch(() => void (asked.get(art) === address && asked.delete(art)));
  return address;
}
