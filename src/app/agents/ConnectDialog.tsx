import { useState } from "react";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { connectSteps, wakeStep } from "./connect";
import styles from "./ConnectDialog.module.css";

/** How to add Liurium to the programs agents run in. */
export function ConnectDialog({ helper }: { helper: string }) {
  return (
    <Dialog
      wide
      title="Connect an agent"
      description="Needed once on this computer, for all projects. Then start a new session in the project’s folder while Liurium is running."
      trigger={<Button size="sm">Connect an agent</Button>}
      actions={<DialogClose>Close</DialogClose>}
    >
      <div className={styles.programs}>
        {[...connectSteps(helper), wakeStep(helper)].map((step) => (
          <div key={step.program} className={styles.program}>
            <h3 className={styles.name}>{step.program}</h3>
            <p className={styles.hint}>{step.hint}</p>
            <CopyBlock text={step.text} what={step.program} />
          </div>
        ))}
      </div>
    </Dialog>
  );
}

function CopyBlock({ text, what }: { text: string; what: string }) {
  const [result, setResult] = useState<"copied" | "failed" | null>(null);
  const copy = () => {
    navigator.clipboard.writeText(text).then(
      () => {
        setResult("copied");
      },
      () => {
        setResult("failed");
      },
    );
  };
  return (
    <>
      <div className={styles.copy}>
        <pre className={styles.code}>{text}</pre>
        <Button size="sm" aria-label={`Copy for ${what}`} onClick={copy}>
          Copy
        </Button>
      </div>
      <p role="status" className={styles.hint}>
        {result === "copied" && "Copied."}
        {result === "failed" &&
          "Could not copy. Select the text and press Ctrl + C."}
      </p>
    </>
  );
}
