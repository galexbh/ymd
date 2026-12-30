import { openExternal } from "../../../../app/native";

/** The servers of the account, whichever it is. */
export const CLOUDFLARE_SERVERS = "https://dash.cloudflare.com/?to=/:account/workers-and-pages";

/** Without a browser there is nothing else to do from here, and the page can be asked for again. */
export const openPage = (address: string | null) => {
  if (address) void openExternal(address).catch(() => {});
};
