import type { ComponentProps } from "react";
import { useTranslation } from "react-i18next";
import { ErrorNotice, Notice } from "../../../ui";
import { troubleText } from "./ask";

/** What did not go well in a room, or on the way to one. */
export function RoomError(props: ComponentProps<typeof ErrorNotice>) {
  const { t } = useTranslation();
  const { code, ...rest } = props;
  if (code !== "unknown") return <ErrorNotice {...props} />;
  const { title, body } = troubleText(t, code);
  return (
    <Notice tone="error" title={title} {...rest}>
      {body}
    </Notice>
  );
}
