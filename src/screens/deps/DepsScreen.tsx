import { useId, useState } from "react";
import { Download, FolderOpen, Info, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  Button,
  Dialog,
  ErrorNotice,
  Figure,
  IconButton,
  Notice,
  Section,
  Skeleton,
  Tag,
  Tooltip,
} from "../../ui";
import { openItem } from "../../ipc/native";
import { isAddon, recommendedMissing, useDeps } from "../../store/deps";
import { useNav } from "../../store/nav";
import { JS_RUNTIME_NAMES } from "../shared/labels";
import { ScreenHeader } from "../shared/ScreenHeader";
import screen from "../shared/screen.module.css";
import { DepsLedger } from "./DepsLedger";
import s from "./deps.module.css";

/** What a card is about, a click away so the cards stay short. */
function MoreInfo({ about, children }: { about: string; children: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const text = useId();
  return (
    <>
      <Tooltip content={t("common.moreInfo")}>
        <IconButton
          icon={Info}
          size="sm"
          aria-haspopup="dialog"
          aria-label={`${t("common.moreInfo")}: ${about}`}
          onClick={() => setOpen(true)}
        />
      </Tooltip>
      <Dialog
        open={open}
        onClose={() => setOpen(false)}
        title={about}
        describedBy={open ? text : undefined}
      >
        <p id={text}>{children}</p>
      </Dialog>
    </>
  );
}

export function DepsScreen() {
  const { t } = useTranslation();
  const report = useDeps((st) => st.report);
  const checking = useDeps((st) => st.checking);
  const installingAll = useDeps((st) => st.installingAll);
  const allError = useDeps((st) => st.allError);
  const loadError = useDeps((st) => st.loadError);
  const nodeBusy = useDeps((st) => !!st.busy.node);
  const { load, installRecommended, install } = useDeps.getState();
  const missing = recommendedMissing(report);

  return (
    <div className={screen.screen}>
      <ScreenHeader
        title={t("nav.deps")}
        description={t("deps.description")}
        actions={
          <>
            <Button
              variant="secondary"
              leadingIcon={RefreshCw}
              loading={checking}
              onClick={() => void load(true)}
              data-testid="deps-check"
            >
              {t("deps.check")}
            </Button>
            <Button
              variant="primary"
              leadingIcon={Download}
              loading={installingAll}
              disabled={missing.length === 0}
              onClick={() => void installRecommended()}
              data-testid="deps-install-all"
            >
              {t("deps.installAll")}
            </Button>
          </>
        }
      />

      {loadError && (
        <ErrorNotice
          code={loadError.code}
          detail={loadError.detail}
          actions={[{ label: t("common.retry"), primary: true, onClick: () => void load() }]}
        />
      )}
      {allError && (
        <Notice
          tone="error"
          title={t("deps.allFailed")}
          detail={allError.detail}
          actions={[
            { label: t("common.retry"), primary: true, onClick: () => void installRecommended() },
          ]}
        >
          {t("deps.allFailedHint")}
        </Notice>
      )}

      {report ? (
        <DepsLedger deps={report.deps.filter((d) => !isAddon(d.id))} caption={t("nav.deps")} />
      ) : (
        <Skeleton count={5} columns={[30, 10, 14, 12, 12, 14]} />
      )}

      {report && (
        <div className={s.blocks}>
          <Section
            title={t("deps.runtime.title")}
            className={s.block}
            actions={
              report.jsRuntime && (
                <MoreInfo about={t("deps.runtime.title")}>{t("deps.runtime.why")}</MoreInfo>
              )
            }
          >
            <div className={s.runtime}>
              {report.jsRuntime ? (
                <>
                  <p className={s.runtimeLine}>
                    {t("deps.runtime.uses")}{" "}
                    <strong>{JS_RUNTIME_NAMES[report.jsRuntime.name]}</strong>
                    {report.jsRuntime.version && <Figure value={report.jsRuntime.version} />}
                    <Tag>
                      {report.jsRuntime.managed
                        ? t("deps.runtime.managed")
                        : t("deps.runtime.system")}
                    </Tag>
                  </p>
                  <p className={screen.path}>{report.jsRuntime.path}</p>
                  {report.jsRuntimesFound.length > 1 && (
                    <>
                      <p className={`${screen.muted} ${screen.small}`}>
                        {t("deps.runtime.alsoFound")}
                      </p>
                      <ul className={s.found}>
                        {report.jsRuntimesFound
                          .filter((r) => r.path !== report.jsRuntime?.path)
                          .map((r) => (
                            <li key={r.path}>
                              <span>{JS_RUNTIME_NAMES[r.name]}</span>
                              {r.version && <Figure value={r.version} muted />}
                              <span className={screen.path}>{r.path}</span>
                            </li>
                          ))}
                      </ul>
                    </>
                  )}
                </>
              ) : (
                <Notice
                  tone="warning"
                  title={t("deps.runtime.noneTitle")}
                  actions={[
                    {
                      label: t("fix.installNode"),
                      primary: true,
                      onClick: () => void install("node"),
                    },
                  ]}
                >
                  {nodeBusy ? t("deps.state.installing") : t("deps.runtime.noneBody")}
                </Notice>
              )}
            </div>
          </Section>

          <Section
            title={t("deps.binDir.title")}
            className={s.block}
            actions={<MoreInfo about={t("deps.binDir.title")}>{t("deps.binDir.hint")}</MoreInfo>}
          >
            <div className={s.runtime}>
              <p className={screen.path} data-testid="deps-bindir">
                {report.binDir}
              </p>
              <div className={screen.inline}>
                <Button
                  size="sm"
                  variant="secondary"
                  leadingIcon={FolderOpen}
                  onClick={() => void openItem({ kind: "binDir" }).catch(() => {})}
                >
                  {t("common.openFolder")}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => useNav.getState().navigate("settings", "advanced")}
                >
                  {t("deps.binDir.change")}
                </Button>
              </div>
            </div>
          </Section>
        </div>
      )}
    </div>
  );
}
