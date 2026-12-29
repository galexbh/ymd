// What a video calls itself is not what its song is called.

/** What sites add to the name of a song, in brackets or not. */
const EXTRAS = [
  /[([【][^)\]】]*[)\]】]/g,
  /\b(official|oficial)\s+((music|lyrics?|hd|4k)\s+)*(videoclip|video|audio|visuali[sz]er)\b/gi,
  /\b(videoclip|video|v[íi]deo|audio|visuali[sz]er|letra|lyrics?)\s+(oficial|official)\b/gi,
  /\b(lyrics?|letra)(\s+(video|v[íi]deo))?\s*$/gi,
  /\b(hd|hq|4k)\b/gi,
  // Who else sings, until the song or the end.
  /\s(ft|feat|featuring)\b\.?\s.*?(?=\s[-–—]\s|$)/gi,
];

/** The title of a video as somebody would write it to look for the lyrics of its song. */
export function songName(title: string): string {
  const tidy = (text: string) =>
    text
      .replace(/\s+/g, " ")
      .replace(/^[\s\-–—|·]+|[\s\-–—|·]+$/g, "")
      .trim();
  const bare = EXTRAS.reduce((text, extra) => text.replace(extra, " "), title);
  // After a bar there is the album, the channel or where it was recorded.
  return tidy(bare.split("|")[0]) || tidy(title);
}
