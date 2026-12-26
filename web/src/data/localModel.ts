import type { ClientRequest } from "../protocol/ClientRequest";

/** What can be asked of a Machine's local model. */
export type LocalModelChange = Extract<ClientRequest, { type: "SET_LOCAL_MODEL" | "TRY_LOCAL_MODEL" | "TEST_LOCAL_MODEL" }>;

/** The Machine runs a release that cannot choose its model from here. */
export class OlderMachineError extends Error {
  constructor() {
    super("This Machine runs an older Sentinal. Update it to choose its model here.");
    this.name = "OlderMachineError";
  }
}
