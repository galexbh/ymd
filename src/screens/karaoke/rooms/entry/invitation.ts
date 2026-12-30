import { useEffect, useState } from "react";
import { api } from "../../../../ipc/commands";

/** What a text is: ymd reads it without connecting to anything. */
export type Reading =
  | { kind: "empty" }
  | { kind: "reading" }
  | { kind: "good"; server: string }
  | { kind: "incomplete" }
  | { kind: "wrong" };

/** It begins like one: the rest was left behind when it was copied. */
const BEGINS = /^https:\/\/[^/\s]+\.workers\.dev(\/|$)/i;

export function useReading(text: string): Reading {
  const [read, setRead] = useState<{ text: string; server: string | null } | null>(null);
  const invitation = text.trim();
  useEffect(() => {
    if (!invitation) return;
    let gone = false;
    api.roomRead(invitation).then(
      (server) => gone || setRead({ text: invitation, server }),
      () => gone || setRead({ text: invitation, server: null }),
    );
    return () => {
      gone = true;
    };
  }, [invitation]);
  if (!invitation) return { kind: "empty" };
  if (read?.text !== invitation) return { kind: "reading" };
  if (read.server) return { kind: "good", server: read.server };
  return { kind: BEGINS.test(invitation) ? "incomplete" : "wrong" };
}
