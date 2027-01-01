// Fails if the built window has what should not reach whoever installs ymd: the drawings of the
// characters and of the stages, which come with the add-on, or the data of the mock backend.
// Usage: node scripts/check-dist.mjs [dist]   (after `vite build`)
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { basename, join, relative } from "node:path";

const IMAGE = /\.(avif|gif|jpe?g|png|svg|webp)$/i;
const TEST = /__tests__|\.test\.|[\\/]src[\\/]test[\\/]/;
/** The images of the window itself. Any other is a drawing of somebody else, or a mistake. */
const OURS = ["src/assets/addons", "src/assets/brand", "public"];
const MOCK = "src/ipc/mock";

const filesIn = (dir) =>
  readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((one) => one.isFile())
    .map((one) => join(one.parentPath, one.name));
const isIn = (path, dir) => !relative(dir, path).startsWith("..");
const hashOf = (bytes) => createHash("sha256").update(bytes).digest("hex");
const read = (paths) => paths.map((path) => readFileSync(path, "utf8")).join("\n");

/** The texts of the mock that nothing else says: with one of them in the window, some of it is.
 * Without a space it can be the name of a command, which the window calls too. */
export function textsOf(mock, published) {
  const all = [...mock.matchAll(/(["'`])([^"'`\\\n$]{16,})\1/g)].map(([, , text]) => text);
  return [...new Set(all)].filter((text) => text.includes(" ") && !published.includes(text));
}

/** What is wrong with the window built in `dist`, from the code in `root`. */
export function problemsOf(dist, root = ".") {
  const built = filesIn(dist);
  const scripts = built.filter((path) => path.endsWith(".js"));
  if (scripts.length === 0) throw new Error(`there is no window in ${dist}`);
  const code = read(scripts);

  const ours = new Set(
    OURS.flatMap((dir) => filesIn(join(root, dir)))
      .filter((path) => IMAGE.test(path))
      .map((path) => hashOf(readFileSync(path))),
  );
  const images = built.filter((path) => IMAGE.test(path) && !ours.has(hashOf(readFileSync(path))));
  // Vite puts the smallest ones inside the code.
  const inlined = [...code.matchAll(/data:image\/[a-z+]+;base64,([\w+/=]+)/g)].filter(
    ([, base64]) => !ours.has(hashOf(Buffer.from(base64, "base64"))),
  );

  const mock = join(root, MOCK);
  const sources = filesIn(join(root, "src")).filter((path) => /\.(tsx?|json)$/.test(path));
  const published = sources.filter((path) => !isIn(path, mock) && !TEST.test(path));
  const texts = textsOf(
    read(sources.filter((path) => isIn(path, mock) && !TEST.test(path))),
    read(published),
  );
  // Without texts to look for, this would be right about anything.
  if (texts.length < 50) throw new Error(`only ${texts.length} texts of ${MOCK} to look for`);
  const said = texts.filter((text) => code.includes(text));

  return [
    ...images.map((path) => `an image that is not of the window: ${basename(path)}`),
    ...(inlined.length > 0
      ? [`${inlined.length} images inside the code that are not of the window`]
      : []),
    ...(said.length > 0
      ? [`${said.length} texts of the mock backend, such as ${JSON.stringify(said[0])}`]
      : []),
  ];
}

if (process.argv[1]?.endsWith("check-dist.mjs")) {
  const problems = problemsOf(process.argv[2] ?? "dist");
  for (const one of problems) console.error(`✖ ${one}`);
  if (problems.length > 0) process.exit(1);
  console.log("✔ The window has no drawings of the karaoke nor data of the mock backend");
}
