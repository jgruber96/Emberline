/*
 * The test double's file dialog.
 *
 * The real engine opens the system's own dialog to pick a picture, a list of
 * names or a folder. The double has no files to pick, so this offers its
 * pretend ones, and the tests pick from it as a person would pick from the
 * system's. tests/helpers/app.tsx shows it beside the app.
 */

import { useEffect, useRef, useState } from "react";
import { Banner, Button, Modal } from "../../src/components/controls";
import { SAMPLE_FILES, SAMPLE_FOLDERS, fileName } from "./files";
import { attachDialog, type DialogRequest } from "./index";

const TITLES: Record<DialogRequest["kind"], string> = { picture: "Choose a picture", names: "Choose a list of names", folder: "Choose a folder" };

export function SampleDialog() {
  const [request, setRequest] = useState<DialogRequest | null>(null);
  const answer = useRef<((path: string | null) => void) | null>(null);

  useEffect(
    () =>
      attachDialog((asked) => {
        // A dialog that is still open is taken as given up on.
        answer.current?.(null);
        setRequest(asked);
        return new Promise((resolve) => {
          answer.current = resolve;
        });
      }),
    [],
  );

  if (!request) return null;
  const close = (path: string | null) => {
    answer.current?.(path);
    answer.current = null;
    setRequest(null);
  };
  const files = request.kind === "folder" ? [] : SAMPLE_FILES.filter((file) => (request.kind === "names" ? file.kind === "names" : file.kind !== "names"));

  return (
    <Modal title={TITLES[request.kind]} onClose={() => close(null)} footer={<Button onClick={() => close(null)}>Cancel</Button>}>
      <Banner tone="caution" title="Sample files">
        The engine is not connected in this build, so this stands in for the system's file dialog. These files exist nowhere: each is here to show one thing.
      </Banner>
      <ul className="pick-list">
        {request.kind === "folder"
          ? SAMPLE_FOLDERS.map((folder) => (
              <li key={folder}>
                <button type="button" className={`pick${folder === request.start ? " active" : ""}`} onClick={() => close(folder)}>
                  <span className="pick-text">
                    <span className="mono">{folder}</span>
                  </span>
                </button>
              </li>
            ))
          : files.map((file) => (
              <li key={file.path}>
                <button type="button" className="pick" onClick={() => close(file.path)}>
                  <span className="pick-text">
                    <span>{fileName(file.path)}</span>
                    <small>{file.about}</small>
                  </span>
                </button>
              </li>
            ))}
      </ul>
    </Modal>
  );
}
