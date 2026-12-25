import { Fragment } from "react";
import { visiblePieces } from "./visibleText";
import styles from "./Question.module.css";

/** Untrusted text with every character that would hide or turn text named by its code,
 *  so what is shown is what is there (M5-019). */
export function Visible({
  text,
  path = false,
}: {
  text: string;
  /** A path may break after each slash before it breaks inside a name. */
  path?: boolean;
}) {
  return visiblePieces(text).map((piece, index) =>
    piece.code === undefined ? (
      path ? (
        <Fragment key={index}>
          {piece.text.split("/").map((part, at) => (
            // The parts of a path never move; it only changes whole.
            <Fragment key={at}>
              {at > 0 && (
                <>
                  /<wbr />
                </>
              )}
              {part}
            </Fragment>
          ))}
        </Fragment>
      ) : (
        piece.text
      )
    ) : (
      // The pieces of a text never move; it only changes whole.
      <span key={index} className={styles.code}>
        {piece.code}
      </span>
    ),
  );
}
