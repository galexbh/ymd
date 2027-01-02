// What is heard in an online room: the song of the own turn, which is opened here, and what somebody
// else sings somewhere else, which ymd opens by itself when it arrives. Of that one the screen only
// chooses how loud it is.
import { api } from "../../../ipc/commands";
import type { SingState, SingTurn } from "../../../ipc/types";
import { Singer, type Volume } from "../singer";

/** Nobody is going to be heard with it any more. */
export const isGone = ({ phase }: SingState) => phase === "ended" || phase === "error";

/** The song is that of the room, whatever its number is in this computer. */
const ROOM_SONG = 0;

/** `attend` is what it begins with. */
export class RoomPlayer extends Singer {
  /** the song of the own turn is being asked for */
  private asking = false;

  constructor(volume: Volume) {
    super(ROOM_SONG, volume);
  }

  /** The song that was left in the middle, as after a long pause: it opens again where it was. */
  goesOn(turn: SingTurn, { score, ...state }: SingState): void {
    if (this.view.state) return;
    this.setTurn(turn);
    const kept = score && { ...score, last: null };
    this.adopt({ ...state, score: kept, phase: "ended", why: "silence", microphone: false });
  }

  protected async ask(turn: SingTurn | null): Promise<SingState> {
    const { microphone = null, delay = 0, clean = true } = turn ?? {};
    this.asking = true;
    try {
      return await api.roomSing({ ...this.volume, microphone, delay, clean });
    } finally {
      this.asking = false;
    }
  }

  protected receive(state: SingState): void {
    const { state: now } = this.view;
    if (!state.remote || state.runId === now?.runId) return super.receive(state);
    // What comes late of somebody who is done takes nobody's place.
    const mine = now && !now.remote && !isGone(now);
    if (!isGone(state) && !this.asking && !mine) this.adopt(state);
  }
}
