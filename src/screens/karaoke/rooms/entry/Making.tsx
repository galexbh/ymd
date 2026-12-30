import { Check, LoaderCircle, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { CommandError, RoomServer } from "../../../../ipc/types";
import { useRooms } from "../../../../store/rooms";
import { Button, Icon, cx, type NoticeAction } from "../../../../ui";
import { RoomError } from "../RoomError";
import { LeftoverNote } from "./Leftover";
import { CLOUDFLARE_SERVERS, openPage } from "./links";
import { Moment } from "./parts";
import type { Step } from "./progress";
import s from "./entry.module.css";

/** The server on its way to the account, or out of it: each step, and what went wrong. */
export function Making({
  server,
  steps,
  onCancel,
}: {
  server: RoomServer;
  steps: Step[];
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const errand = useRooms((st) => st.errand);
  const { state } = server;
  const failed = state.kind === "failed";
  const facts: Partial<Record<Step["name"], string | null>> = {
    account: server.account?.name,
    address: server.address,
  };
  const now = steps.findIndex((step) => step.state === "now");
  const what = errand === "update" || errand === "remove" ? errand : "make";
  const title = failed
    ? t(`karaoke.online.making.${what}Failed`)
    : state.kind !== "making"
      ? t("karaoke.online.making.done")
      : t(`karaoke.online.making.${errand === "cancel" ? "cancel" : what}`);
  return (
    <Moment
      // Whoever uses the keyboard goes to what to do about it.
      key={failed ? "failed" : "making"}
      title={title}
      aside={failed && <Failure error={state.error} server={server} />}
    >
      <ol className={s.steps}>
        {steps.map(({ name, state: how }, i) => (
          <li key={name} data-state={how} aria-current={how === "now" ? "step" : undefined}>
            <span className={s.mark} aria-hidden="true">
              {how === "later" ? (
                i + 1
              ) : (
                <Icon
                  icon={how === "done" ? Check : how === "failed" ? X : LoaderCircle}
                  size={14}
                  className={cx(how === "now" && s.turning)}
                />
              )}
            </span>
            <span>
              {t(`karaoke.online.making.steps.${name}`)}
              {how !== "later" && (
                <span className="visually-hidden">, {t(`karaoke.online.making.state.${how}`)}</span>
              )}
            </span>
            {how === "done" && facts[name] && (
              <span className={s.fact} title={facts[name]}>
                {facts[name]}
              </span>
            )}
          </li>
        ))}
      </ol>
      <p className="visually-hidden" role="status">
        {now >= 0 &&
          t("karaoke.online.making.progress", {
            n: now + 1,
            of: steps.length,
            name: t(`karaoke.online.making.steps.${steps[now].name}`),
          })}
      </p>
      {/* While the permission is given back there is nothing left to stop. */}
      {(failed || (state.kind === "making" && state.step !== "giving_back")) && (
        <div className={s.actions}>
          <Button onClick={onCancel}>{t("common.cancel")}</Button>
        </div>
      )}
    </Moment>
  );
}

function Failure({ error, server }: { error: CommandError; server: RoomServer }) {
  const { t } = useTranslation();
  const { errand, byHand, makeServer, removeServer } = useRooms();
  const { code, detail } = error;
  // Each try needs another permission: the one of the last one was given back.
  const retry = (account: string | null) => () =>
    void (errand === "remove" ? removeServer(byHand) : makeServer(account, byHand));
  const same = retry(server.account?.id ?? null);
  const again = {
    cloudflare_email: t("karaoke.online.making.confirmed"),
    cloudflare_denied: t("karaoke.online.making.reconnect"),
    cloudflare_permission: t("karaoke.online.making.reconnect"),
  }[code as string];
  const actions: NoticeAction[] = [
    { label: again ?? t("common.retry"), primary: true, onClick: same },
  ];
  if (code === "cloudflare_name_taken") {
    actions.push(
      {
        label: t("karaoke.online.byHand.openIt"),
        onClick: () => openPage(CLOUDFLARE_SERVERS),
      },
      { label: t("karaoke.online.making.otherAccount"), onClick: retry(null) },
    );
  }
  return (
    <>
      <RoomError code={code} detail={detail} actions={actions} />
      {server.leftover && <LeftoverNote page={server.page} />}
    </>
  );
}
