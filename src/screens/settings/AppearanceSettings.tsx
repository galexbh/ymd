import { useState, type ReactNode } from "react";
import {
  ALargeSmall,
  Check,
  Monitor,
  Moon,
  Palette,
  Rows3,
  SquareRoundCorner,
  Sun,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Density, Radius, ThemeMode, ThemeSettings } from "../../ipc/types";
import {
  Accession,
  Button,
  Figure,
  Icon,
  ProgressBar,
  Section,
  SegmentedControl,
  StatusChip,
  TextField,
} from "../../ui";
import { CURATED_ACCENTS, deriveAccent, isHex, normalizeHex } from "../../theme/accent";
import { FONT_SCALE_MAX, FONT_SCALE_MIN } from "../../theme/applyTheme";
import { useResolvedTheme, useTheme } from "../../theme/useTheme";
import { useSettings } from "../../store/settings";
import s from "./settings.module.css";

/** One choice: icon and label on the left, its control on the right. */
function OptionRow({
  icon,
  label,
  labelId,
  hint,
  children,
}: {
  icon: LucideIcon;
  label: ReactNode;
  labelId?: string;
  hint?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className={s.optionRow}>
      <Icon icon={icon} size={18} className={s.optionIcon} />
      <div className={s.optionText}>
        <p className={s.optionLabel} id={labelId}>
          {label}
        </p>
        {hint}
      </div>
      <div className={s.optionControl}>{children}</div>
    </div>
  );
}

export function AppearanceSettings() {
  const { t } = useTranslation();
  const settings = useSettings((st) => st.settings)!;
  const update = useSettings((st) => st.update);
  const resolved = useResolvedTheme();
  const adjusted = useTheme((st) => st.accentAdjusted);
  const theme = settings.theme;
  const curated = CURATED_ACCENTS.find((a) => a.hex === (theme.accent ?? CURATED_ACCENTS[0].hex));
  const [custom, setCustom] = useState(curated ? "" : (theme.accent ?? ""));
  const customValid = isHex(custom) && /^#?[0-9a-f]{6}$/i.test(custom.trim());

  const setTheme = (patch: Partial<ThemeSettings>, debounce?: number) =>
    update((x) => ({ ...x, theme: { ...x.theme, ...patch } }), { debounce });

  return (
    <>
      <Section title={t("appearance.title")}>
        <div className={s.rows}>
          <OptionRow icon={Sun} label={t("appearance.theme.label")}>
            <SegmentedControl<ThemeMode>
              label={t("appearance.theme.label")}
              value={theme.mode}
              onChange={(mode) => setTheme({ mode })}
              options={[
                { value: "system", label: t("appearance.theme.system"), icon: Monitor },
                { value: "light", label: t("appearance.theme.light"), icon: Sun },
                { value: "dark", label: t("appearance.theme.dark"), icon: Moon },
              ]}
            />
          </OptionRow>

          <OptionRow icon={Palette} label={t("appearance.accent.label")} labelId="accent-label">
            <div role="radiogroup" aria-labelledby="accent-label" className={s.swatches}>
              {CURATED_ACCENTS.map((a) => {
                const on = curated?.id === a.id && !custom;
                return (
                  <button
                    key={a.id}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    className={s.swatch}
                    style={{ background: a[resolved] }}
                    title={t(`appearance.accent.names.${a.id as "violet"}`)}
                    data-testid={`settings-accent-${a.id}`}
                    onClick={() => {
                      setCustom("");
                      setTheme({ accent: a.id === "violet" ? null : a.hex });
                    }}
                  >
                    <span className="visually-hidden">
                      {t(`appearance.accent.names.${a.id as "violet"}`)}
                    </span>
                    {on && <Icon icon={Check} size={14} className={s.swatchCheck} />}
                  </button>
                );
              })}
            </div>
            <div className={s.customAccent}>
              <TextField
                label={t("appearance.accent.custom")}
                mono
                value={custom}
                placeholder="#5b3fc4"
                maxLength={7}
                error={custom && !customValid ? t("appearance.accent.invalid") : undefined}
                hint={t("appearance.accent.customHint")}
                onChange={(e) => {
                  const v = e.target.value;
                  setCustom(v);
                  if (/^#?[0-9a-f]{6}$/i.test(v.trim())) {
                    setTheme({ accent: normalizeHex(v.startsWith("#") ? v : `#${v}`) }, 300);
                  }
                }}
              />
              {customValid && (
                <span
                  className={s.customChip}
                  style={{ background: deriveAccent(normalizeHex(custom), resolved).accent }}
                  aria-hidden="true"
                />
              )}
            </div>
            {adjusted && theme.accent && (
              <p className={s.fieldHint}>{t("appearance.accent.adjusted")}</p>
            )}
            {theme.accent && (
              <div>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setCustom("");
                    setTheme({ accent: null });
                  }}
                >
                  {t("appearance.accent.reset")}
                </Button>
              </div>
            )}
          </OptionRow>

          <OptionRow icon={Rows3} label={t("appearance.density.label")}>
            <SegmentedControl<Density>
              label={t("appearance.density.label")}
              value={theme.density}
              onChange={(density) => setTheme({ density })}
              options={[
                { value: "comfortable", label: t("appearance.density.comfortable") },
                { value: "compact", label: t("appearance.density.compact") },
              ]}
            />
          </OptionRow>

          <OptionRow icon={SquareRoundCorner} label={t("appearance.radius.label")}>
            <SegmentedControl<Radius>
              label={t("appearance.radius.label")}
              value={theme.radius}
              onChange={(radius) => setTheme({ radius })}
              options={[
                { value: "sharp", label: t("appearance.radius.sharp") },
                { value: "soft", label: t("appearance.radius.soft") },
                { value: "round", label: t("appearance.radius.round") },
              ]}
            />
          </OptionRow>

          <OptionRow
            icon={ALargeSmall}
            label={<label htmlFor="font-scale">{t("appearance.fontScale.label")}</label>}
            hint={
              <p id="font-scale-hint" className={s.sliderHint}>
                {t("appearance.fontScale.hint")}
              </p>
            }
          >
            <div className={s.scale}>
              <input
                id="font-scale"
                type="range"
                min={FONT_SCALE_MIN}
                max={FONT_SCALE_MAX}
                step={0.025}
                value={theme.fontScale}
                aria-describedby="font-scale-hint"
                onChange={(e) => setTheme({ fontScale: Number(e.target.value) }, 300)}
              />
              <Figure value={`${Math.round(theme.fontScale * 100)} %`} className={s.sliderValue} />
            </div>
          </OptionRow>
        </div>
      </Section>

      <Section title={t("settings.appearance.preview")}>
        <div className={s.preview} data-testid="appearance-preview" aria-hidden="true">
          <div className={s.previewBody}>
            <span className={s.previewTitle}>{t("settings.appearance.previewTitle")}</span>
            <ProgressBar fraction={0.62} />
            <div className={s.previewMeta}>
              <StatusChip stage="downloading" />
              <StatusChip stage="done" />
              <Accession seq={128} />
              <Figure value="8,4" unit="MiB/s" />
            </div>
          </div>
          <Button variant="primary" size="sm" tabIndex={-1}>
            {t("receive.ingest")}
          </Button>
        </div>
      </Section>
    </>
  );
}
