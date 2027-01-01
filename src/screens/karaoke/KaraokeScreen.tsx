import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  Blocks,
  Clock,
  MicVocal,
  Music,
  NotebookPen,
  Plus,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { currentLocale } from "../../i18n";
import { toCommandError } from "../../ipc/commands";
import type { CommandError, KaraokePrep, KaraokePrepStage, KaraokeSong } from "../../ipc/types";
import { useAlbums } from "../../store/albums";
import { depById, hasKaraoke, useDeps } from "../../store/deps";
import { useHistory } from "../../store/history";
import { songsIn, toReview, useKaraoke } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import { placeOf, useRooms } from "../../store/rooms";
import {
  Button,
  Dialog,
  EmptyState,
  ErrorNotice,
  Icon,
  IconButton,
  Menu,
  ProgressBar,
  Select,
  Skeleton,
  Thumb,
  Tooltip,
  cx,
  formatDuration,
  formatPercent,
  useToasts,
} from "../../ui";
import { ScreenHeader } from "../shared/ScreenHeader";
import screen from "../shared/screen.module.css";
import { BeforeScreen } from "./BeforeScreen";
import { LyricsScreen } from "./LyricsScreen";
import { formatPoints } from "./points";
import { PrepareDialog } from "./PrepareDialog";
import { PrepNotice } from "./PrepNotice";
import { CreateScreen } from "./rooms/entry/CreateScreen";
import { EnterScreen } from "./rooms/entry/EnterScreen";
import { RoomLimit } from "./rooms/entry/LimitScreen";
import { OnlineMenu, StillThere } from "./rooms/entry/Online";
import { RoomScreen } from "./rooms/RoomScreen";
import { SingScreen } from "./SingScreen";
import s from "./karaoke.module.css";

/** What the list of albums says for all the songs; no album has such an id. */
const EVERY_SONG = "";

/** Karaoke: the songs, and over them the lyrics of one, what is chosen before singing it, the song
 * itself, or the online room. */
export function KaraokeScreen() {
  const { t } = useTranslation();
  const known = useDeps((st) => st.report !== null);
  const present = useDeps((st) => hasKaraoke(st.report));
  const behind = useDeps((st) => depById(st.report, "karaoke")?.updateAvailable === true);
  const view = useNav((n) => n.karaoke);
  const songs = useKaraoke((st) => st.songs);
  const song = "itemId" in view ? songs?.find((one) => one.itemId === view.itemId) : null;
  const place = useRooms((st) => placeOf(st.room));
  const limited = useRooms(({ room }) => room?.phase.kind === "out" && room.phase.why === "limit");
  if (!known || !present) {
    return (
      <div className={screen.screen}>
        <ScreenHeader title={t("nav.karaoke")} />
        {known ? (
          <EmptyState
            icon={Blocks}
            title={t("error.karaoke_missing.title")}
            actions={
              <Button variant="secondary" onClick={() => useNav.getState().navigate("addons")}>
                {t("fix.addons")}
              </Button>
            }
          >
            <p>{t("karaoke.absent.body")}</p>
          </EmptyState>
        ) : (
          <Skeleton count={4} />
        )}
      </div>
    );
  }
  if (behind) return <Behind />;
  if (view.kind === "create") return <CreateScreen />;
  if (view.kind === "enter" || (view.kind === "room" && place === "door")) return <EnterScreen />;
  if (view.kind === "room" && place) return limited ? <RoomLimit /> : <RoomScreen />;
  if (song && view.kind === "sing") return <SingScreen key={song.itemId} song={song} />;
  if (song && view.kind === "before") return <BeforeScreen key={song.itemId} song={song} />;
  if (song && view.kind === "lyrics") return <LyricsScreen key={song.itemId} song={song} />;
  return <Songs songs={songs} />;
}

/** The program there is goes with another version of ymd. */
function Behind() {
  const { t } = useTranslation();
  const installing = useDeps((st) => st.busy.karaoke === "install");
  const error = useDeps((st) => st.errors.karaoke);
  return (
    <div className={screen.screen}>
      <ScreenHeader title={t("nav.karaoke")} />
      {error && <ErrorNotice code={error.code} detail={error.detail} />}
      <EmptyState
        icon={MicVocal}
        title={t("karaoke.behind.title")}
        actions={
          <Button
            variant="primary"
            leadingIcon={RefreshCw}
            loading={installing}
            onClick={() => void useDeps.getState().install("karaoke")}
          >
            {t("deps.update")}
          </Button>
        }
      >
        <p>{t("karaoke.behind.body")}</p>
      </EmptyState>
    </div>
  );
}

function addSong(t: TFunction) {
  useNav.getState().navigate("catalog");
  useToasts.getState().push({ tone: "info", title: t("karaoke.addHint") });
}

function Songs({ songs }: { songs: KaraokeSong[] | null }) {
  const { t } = useTranslation();
  const error = useKaraoke((st) => st.songsError);
  const byItem = useKaraoke((st) => st.byItem);
  const album = useKaraoke((st) => st.album);
  const [asking, setAsking] = useState<{ id: number; title: string } | null>(null);
  const [leaving, setLeaving] = useState<KaraokeSong | null>(null);
  const top = useRef<HTMLButtonElement>(null);
  const runs = Object.values(byItem);
  const failed = runs.filter((run) => run.stage === "error");
  // One that is being prepared again shows as such, and not twice. They are there with any album:
  // here is where they are followed and canceled.
  const preparing = runs.filter((run) => run.stage !== "error");
  const ready =
    songs &&
    songsIn(songs, album).filter((song) => !preparing.some((run) => run.itemId === song.itemId));
  const backToTop = () => top.current?.focus();
  const add = (
    <Button ref={top} variant="primary" leadingIcon={Plus} onClick={() => addSong(t)}>
      {t("karaoke.add")}
    </Button>
  );
  return (
    <div className={screen.screen}>
      <ScreenHeader
        title={t("nav.karaoke")}
        description={t("karaoke.description")}
        actions={
          <>
            <OnlineMenu />
            {add}
          </>
        }
      />
      <StillThere />
      {failed.map((run) => (
        <div key={run.runId} className={s.failed}>
          {/* The notice itself says it to a screen reader. */}
          <p className={s.dialogTitle} aria-hidden="true">
            {run.title}
          </p>
          <PrepNotice
            run={run}
            onChooseLyrics={() => setAsking({ id: run.itemId, title: run.title })}
            backToRow={backToTop}
          />
        </div>
      ))}
      {error && (
        <ErrorNotice
          code={error.code}
          detail={error.detail}
          actions={[
            {
              label: t("common.retry"),
              primary: true,
              onClick: () => void useKaraoke.getState().loadSongs(),
            },
          ]}
        />
      )}
      {songs && <AlbumPick songs={songs} />}
      {!ready ? (
        !error && <Skeleton count={4} columns={[12, 60]} />
      ) : ready.length + preparing.length > 0 ? (
        <ul className={s.songs} data-testid="karaoke-songs">
          {preparing.map((run) => (
            <Preparing key={run.runId} run={run} onCancel={backToTop} />
          ))}
          {ready.map((song) => (
            <Song key={song.itemId} song={song} onRemove={() => setLeaving(song)} />
          ))}
        </ul>
      ) : (
        <EmptyState
          icon={MicVocal}
          title={t("karaoke.empty.title")}
          actions={
            <Button variant="secondary" onClick={() => useNav.getState().navigate("catalog")}>
              {t("karaoke.empty.action")}
            </Button>
          }
        >
          <p>{t("karaoke.empty.body")}</p>
        </EmptyState>
      )}
      <PrepareDialog item={asking} onClose={() => setAsking(null)} />
      {leaving && (
        <RemoveDialog
          song={leaving}
          onClose={(removed) => {
            setLeaving(null);
            if (removed) backToTop();
          }}
        />
      )}
    </div>
  );
}

/** Which songs to see, when some of them are in an album. */
function AlbumPick({ songs }: { songs: KaraokeSong[] }) {
  const { t } = useTranslation();
  const album = useKaraoke((st) => st.album);
  const albums = useAlbums((st) => st.albums);
  useEffect(() => void useAlbums.getState().load(), []);
  const some = albums?.filter(({ id }) => songsIn(songs, id).length > 0) ?? [];
  if (some.length === 0) return null;
  return (
    <Select
      label={t("karaoke.album")}
      fieldClassName={s.album}
      value={album ?? EVERY_SONG}
      onChange={({ target }) =>
        useKaraoke.getState().setAlbum(target.value === EVERY_SONG ? null : Number(target.value))
      }
      options={[
        { value: EVERY_SONG, label: t("karaoke.everySong") },
        ...some.map(({ id, name }) => ({ value: String(id), label: name })),
      ]}
    />
  );
}

function Item({
  thumbnail,
  title,
  dim,
  children,
}: {
  thumbnail?: string | null;
  title: string;
  dim?: boolean;
  children: ReactNode;
}) {
  return (
    <>
      <Thumb
        src={thumbnail}
        width="4rem"
        fallback={Music}
        className={cx(s.cover, dim && s.coverDim)}
      />
      <span className={s.text}>
        <span className={s.name} title={title}>
          {title}
        </span>
        {children}
      </span>
    </>
  );
}

function Song({ song, onRemove }: { song: KaraokeSong; onRemove: () => void }) {
  const { t } = useTranslation();
  const { openSong } = useNav.getState();
  const { itemId, title } = song;
  const pending = toReview(song);
  const best = Math.max(0, ...song.best.map((mark) => mark.points));
  const review = {
    label: t("karaoke.review"),
    icon: NotebookPen,
    onSelect: () => openSong("lyrics", itemId),
  };
  const sing = {
    label: t("karaoke.sing"),
    icon: MicVocal,
    onSelect: () => openSong("before", itemId),
  };
  return (
    <li className={s.song} data-testid={`karaoke-song-${itemId}`}>
      <button
        type="button"
        className={s.open}
        onClick={() => openSong(pending ? "lyrics" : "before", itemId)}
      >
        <Item thumbnail={song.thumbnail} title={title}>
          {pending ? (
            <span className={s.toReview}>{t("karaoke.toReview")}</span>
          ) : (
            <span className={cx(s.fact, "figure")}>
              {formatDuration(Math.round(song.ms / 1000))}
              {best > 0 && ` · ${t("karaoke.bestMark", { points: formatPoints(best) })}`}
            </span>
          )}
        </Item>
      </button>
      <Menu
        label={t("catalog.moreNamed", { title })}
        tooltip={t("catalog.more")}
        items={[
          ...(pending ? [review, sing] : [sing, review]),
          { label: t("karaoke.remove"), icon: Trash2, onSelect: onRemove },
        ]}
      />
    </li>
  );
}

type LiveStage = Exclude<KaraokePrepStage, "done" | "error" | "canceled">;

function Preparing({ run, onCancel }: { run: KaraokePrep; onCancel: () => void }) {
  const { t } = useTranslation();
  const { title, progress } = run;
  // The Catálogo is where it was asked for, so its picture is at hand.
  const thumbnail = useHistory((st) => st.items.find((item) => item.id === run.itemId)?.thumbnail);
  return (
    <li className={s.song} data-testid={`karaoke-prep-${run.itemId}`}>
      <div className={s.open}>
        <Item thumbnail={thumbnail} title={title} dim>
          <span className={s.fact}>
            {run.stage === "queued" && <Icon icon={Clock} size={13} />}
            <span role="status">
              <span className="visually-hidden">{title}: </span>
              {t(`karaoke.stage.${run.stage as LiveStage}`)}
            </span>
            {progress !== null && ` · ${formatPercent(progress, currentLocale())}`}
          </span>
          {progress !== null && (
            <ProgressBar
              className={s.progress}
              fraction={progress}
              label={t("karaoke.progressNamed", { title })}
            />
          )}
        </Item>
      </div>
      <Tooltip align="end" content={t("karaoke.cancel")}>
        <IconButton
          icon={X}
          size="sm"
          aria-label={t("karaoke.cancelNamed", { title })}
          onClick={() => {
            // The button goes with the work.
            onCancel();
            void useKaraoke.getState().cancel(run.runId);
          }}
        />
      </Tooltip>
    </li>
  );
}

function RemoveDialog({
  song,
  onClose,
}: {
  song: KaraokeSong;
  /** what had the focus is gone with a song that was removed */
  onClose: (removed: boolean) => void;
}) {
  const { t } = useTranslation();
  const [removing, setRemoving] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const remove = async () => {
    setRemoving(true);
    try {
      await useKaraoke.getState().remove(song.itemId);
      onClose(true);
    } catch (e) {
      setError(toCommandError(e));
      setRemoving(false);
    }
  };
  return (
    <Dialog
      open
      onClose={() => onClose(false)}
      title={t("karaoke.confirm.title")}
      footer={
        <>
          <Button variant="ghost" onClick={() => onClose(false)}>
            {t("common.cancel")}
          </Button>
          <Button variant="danger" loading={removing} onClick={() => void remove()}>
            {t("common.remove")}
          </Button>
        </>
      }
    >
      <p className={s.dialogTitle}>{song.title}</p>
      <p>{t("karaoke.confirm.body")}</p>
      {song.missing && <p>{t("karaoke.confirm.missing")}</p>}
      {error && <ErrorNotice code={error.code} detail={error.detail} />}
    </Dialog>
  );
}
