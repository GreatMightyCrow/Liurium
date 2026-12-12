import { Search } from "lucide-react";
import { type SubmitEvent, useState } from "react";
import { useLocation } from "wouter";
import { requestSearch } from "../notes/searchRequest";
import styles from "./Dashboard.module.css";

// The Dashboard's search field, in the page header (draft 4c, M4-006). It hands its
// words to the Search tab of the Notes page (owner decision): the results, the
// project choice and the keys all live there.
export function SearchField() {
  const [term, setTerm] = useState("");
  const [, navigate] = useLocation();

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    const words = term.trim();
    if (words === "") {
      return;
    }
    requestSearch(words);
    navigate("/notes");
  };

  return (
    <form role="search" className={styles.search} onSubmit={submit}>
      <Search className={styles.icon} strokeWidth={1.5} aria-hidden />
      <input
        className={styles.input}
        type="search"
        aria-label="Search notes"
        placeholder="Search notes"
        spellCheck={false}
        autoComplete="off"
        value={term}
        onChange={(event) => {
          setTerm(event.target.value);
        }}
      />
    </form>
  );
}
