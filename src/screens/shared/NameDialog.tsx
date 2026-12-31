import { useId, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../ipc/commands";
import type { CommandError } from "../../ipc/types";
import { ALBUM_NAME_CHARS } from "../../store/albumName";
import { Button, Dialog, TextField } from "../../ui";

/** Asks for the name of an album. */
export function NameDialog({
  title,
  action,
  hint,
  initial = "",
  onSave,
  onClose,
}: {
  title: string;
  /** what the button does with the name */
  action: string;
  hint?: ReactNode;
  initial?: string;
  /** What it throws is said next to the name, and the dialog stays. */
  onSave: (name: string) => void | Promise<void>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const form = useId();
  const [name, setName] = useState(initial);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState<CommandError | null>(null);
  const save = async () => {
    setSaving(true);
    try {
      await onSave(name);
      onClose();
    } catch (e) {
      setFailed(toCommandError(e));
      setSaving(false);
    }
  };
  return (
    <Dialog
      open
      onClose={onClose}
      title={title}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button variant="primary" type="submit" form={form} loading={saving}>
            {action}
          </Button>
        </>
      }
    >
      <form
        id={form}
        onSubmit={(e) => {
          e.preventDefault();
          if (!saving) void save();
        }}
      >
        <TextField
          label={t("catalog.album.name")}
          maxLength={ALBUM_NAME_CHARS}
          autoComplete="off"
          hint={hint}
          value={name}
          error={failed && t(`error.${failed.code}.title`)}
          onChange={(e) => {
            setName(e.target.value);
            setFailed(null);
          }}
          onFocus={(e) => e.target.select()}
        />
      </form>
    </Dialog>
  );
}
