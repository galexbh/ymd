// The door of a room, for whoever opened it. Who is refused can call again with the same invitation,
// and at the door there is only room for a few: with another invitation, those are left out.
import { api } from "../../../ipc/commands";
import type { Room } from "../../../ipc/types";
import { useRoomStage } from "../../../store/roomStage";
import { PEOPLE_MAX } from "./people";

/** How many can wait at the door. Whoever comes after them is told that the room is full. */
export const CALLS_MAX = 4;

/** Whether somebody else can come in, and somebody is there to let them in. */
export const isOpen = ({ host, phase, people }: Room) =>
  host && phase.kind === "in" && people.length < PEOPLE_MAX;

export function answer({ roomId }: Room, call: number, comesIn: boolean): Promise<void> {
  if (comesIn) return api.roomAdmit(call);
  useRoomStage.setState({ refusedIn: roomId });
  return api.roomRefuse(call);
}

/** Nobody leaves the room. The new one has to be copied, for those who are still to come. */
export async function changeInvitation({ roomId }: Room): Promise<void> {
  await api.renewRoom();
  useRoomStage.setState({ refusedIn: null, renewedIn: roomId });
}

/** It changes the invitation too. */
export async function putOut(id: number): Promise<void> {
  await api.roomPutOut(id);
  useRoomStage.setState({ refusedIn: null });
}

/** It is of use to have another invitation. */
export function useIsPestered({ roomId, knocks }: Room): boolean {
  const refused = useRoomStage((st) => st.refusedIn === roomId);
  return refused || knocks.length >= CALLS_MAX;
}

/** There is a new invitation, that nobody copied yet. */
export const useIsRenewed = ({ roomId }: Room): boolean =>
  useRoomStage((st) => st.renewedIn === roomId);

export const invitationCopied = () => useRoomStage.setState({ renewedIn: null });
