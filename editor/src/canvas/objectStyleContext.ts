// The name of the project object style for the objects below, when it is not
// the one of the open project: the preview of the «Style» tab draws the draft.
// `undefined` = no override, the canvas reads the project in the store.
import { createContext } from "react";

export const ObjectStyleOverride = createContext<string | undefined>(undefined);
