import { FileText, LocateFixed, PanelRightClose } from "lucide-react";
import { Button } from "../../ui/Button";
import { IconButton } from "../../ui/IconButton";
import { KindMark, kindNames } from "./KindMark";
import { linksOf, type ViewGraph } from "./model";
import styles from "./GraphPanel.module.css";

interface GraphPanelProps {
  graph: ViewGraph;
  selected: number | null;
  /** Links of the selected node that lead to nodes the filters hide. */
  hiddenLinks: number;
  onSelect: (index: number) => void;
  onOpen: (index: number) => void;
  onCenter: (index: number) => void;
  onHide: () => void;
}

export const hiddenText = (count: number) =>
  `${String(count)} more ${count === 1 ? "link is" : "links are"} hidden by the filters.`;

// The side panel of the Graph page (owner decision Q2: G2, collapsible). It
// shows the selected node and its links as lists, which is also the drawing's
// text alternative: every node the graph shows is reachable from here by name.
export function GraphPanel({
  graph,
  selected,
  hiddenLinks,
  onSelect,
  onOpen,
  onCenter,
  onHide,
}: GraphPanelProps) {
  const node = selected === null ? null : graph.nodes[selected];
  const links = selected === null ? null : linksOf(graph, selected);
  return (
    <aside className={styles.panel} aria-label="Selected node">
      <div className={styles.top}>
        {node === null ? (
          <p className={styles.quiet}>
            Select a node to see its links. Arrow keys move between nodes.
          </p>
        ) : (
          <div className={styles.titles}>
            <h2 className={styles.name}>{node.label}</h2>
            <p className={styles.detail}>
              {node.kind === "note" && node.folder !== "" ? (
                <span className={styles.folder}>{node.folder}</span>
              ) : node.kind === "missing" ? (
                "Missing note, not created yet"
              ) : node.kind === "note" ? (
                "Note"
              ) : (
                kindNames[node.kind]
              )}
            </p>
          </div>
        )}
        <IconButton
          label="Hide panel"
          icon={PanelRightClose}
          size="sm"
          onClick={onHide}
        />
      </div>
      {node !== null && selected !== null && links !== null && (
        <>
          <div className={styles.actions}>
            {node.path !== null && (
              <Button
                size="sm"
                onClick={() => {
                  onOpen(selected);
                }}
              >
                <FileText
                  className={styles.icon}
                  strokeWidth={1.5}
                  aria-hidden
                />
                Open note
              </Button>
            )}
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                onCenter(selected);
              }}
            >
              <LocateFixed
                className={styles.icon}
                strokeWidth={1.5}
                aria-hidden
              />
              Center
            </Button>
          </div>
          <LinkList
            title="Links to"
            graph={graph}
            indexes={links.out}
            onSelect={onSelect}
          />
          <LinkList
            title="Linked from"
            graph={graph}
            indexes={links.in}
            onSelect={onSelect}
          />
          {hiddenLinks > 0 && (
            <p className={styles.quiet}>{hiddenText(hiddenLinks)}</p>
          )}
        </>
      )}
    </aside>
  );
}

function LinkList({
  title,
  graph,
  indexes,
  onSelect,
}: {
  title: string;
  graph: ViewGraph;
  indexes: number[];
  onSelect: (index: number) => void;
}) {
  return (
    <section className={styles.section} aria-label={title}>
      <h3 className={styles.heading}>
        {title} <span className={styles.count}>{indexes.length}</span>
      </h3>
      {indexes.length === 0 ? (
        <p className={styles.quiet}>None</p>
      ) : (
        <ul className={styles.rows}>
          {indexes.map((index) => {
            const item = graph.nodes[index];
            return (
              <li key={item.key}>
                <button
                  type="button"
                  className={styles.row}
                  onClick={() => {
                    onSelect(index);
                  }}
                >
                  <KindMark kind={item.kind} />
                  <span className={styles.label}>{item.label}</span>
                  <span className={styles.aside}>
                    {item.kind === "note"
                      ? item.folder
                      : item.kind === "missing"
                        ? "not created"
                        : kindNames[item.kind]}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
