export interface PoolRoomState {
  focused: boolean;
  story: boolean;
  poolOff: boolean;
  editionPool: boolean;
}

/** Focus temporarily hides the pool but does not change its saved preference. */
export function poolAfterShow(state: PoolRoomState): PoolRoomState {
  return { ...state, focused: false, poolOff: state.story ? false : state.poolOff, editionPool: state.story ? state.editionPool : true };
}

/** Ctrl+Alt+B exits Focus into an open pool; elsewhere it toggles the saved preference. */
export function poolAfterToggle(state: PoolRoomState): PoolRoomState {
  if (state.focused) return poolAfterShow(state);
  return state.story
    ? { ...state, poolOff: !state.poolOff }
    : { ...state, editionPool: !state.editionPool };
}

/** Story can hide its photo strip independently; Focus and edition tabs use canvas mode. */
export const inProjectsCanvas = (focused: boolean, story: boolean): boolean => focused || !story;

export type PreviewKeyAction = "exit" | "next" | "previous" | "pass" | "swallow";

/** The spread preview permits navigation and ordinary control focus, and blocks edit keys. */
export function previewKeyAction(key: string, modified: boolean, button: boolean): PreviewKeyAction {
  if (key === "Escape") return "exit";
  if (!modified && (key === "ArrowRight" || key === "PageDown")) return "next";
  if (!modified && (key === "ArrowLeft" || key === "PageUp")) return "previous";
  if (key === "Tab" || ((key === "Enter" || key === " ") && button)) return "pass";
  return "swallow";
}

export interface HiddenReview {
  spreadId: string;
  restore: boolean;
}

/** Reveals hidden content only for a page under review, restoring it after leaving that spread. */
export function revealForReview(showHidden: boolean, review: HiddenReview | null, spreadId: string, hasHidden: boolean) {
  let visible = showHidden;
  let next = review;
  if (next && next.spreadId !== spreadId) {
    visible = next.restore;
    next = null;
  }
  if (hasHidden && !visible) {
    next = { spreadId, restore: visible };
    visible = true;
  }
  return { showHidden: visible, review: next };
}

export function leaveHiddenReview(showHidden: boolean, review: HiddenReview | null, spreadId: string) {
  return review && review.spreadId !== spreadId
    ? { showHidden: review.restore, review: null }
    : { showHidden, review };
}
