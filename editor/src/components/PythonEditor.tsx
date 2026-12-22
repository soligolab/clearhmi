import { useEffect, useImperativeHandle, useRef, forwardRef } from "react";
import { EditorView, keymap, lineNumbers, highlightActiveLine } from "@codemirror/view";
import { EditorState, Compartment, type Extension } from "@codemirror/state";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { python } from "@codemirror/lang-python";
import { oneDark } from "@codemirror/theme-one-dark";
import { FONT_IDE_MONO } from "@/ui/fontIde";

export interface PythonEditorHandle {
  /** Insert text at the current cursor position, replacing any selection. */
  insertAtCursor: (text: string) => void;
  /** Focus the editor surface. */
  focus: () => void;
  /** Porta il cursore all'inizio della riga `riga` (1-based) e la mostra: il
   *  clic su un rilievo di «Controlla» (08-11-2026). */
  vaiARiga: (riga: number) => void;
}

interface PythonEditorProps {
  value: string;
  onChange: (next: string) => void;
  height?: number | string;
  /** When true, intercepts Tab so it indents instead of leaving the field. */
  indentTab?: boolean;
  /** Read-only mode for preview. */
  readOnly?: boolean;
  /** Estensioni in più, lette solo alla creazione: il completamento e gli
   *  avvisi dell'editor della logica (L2, 10-11-2026). Leggono il loro
   *  contesto da un ref, perché l'editor non si ricrea. */
  estensioni?: Extension[];
}

/**
 * CodeMirror 6 wrapper for Python code. Used by the logic editor
 * (`editor/LogicaEditor.tsx`) for the body of functions and scripts.
 *
 * Keeps state in a single EditorView instance so undo/redo within the
 * editor survives React re-renders. External `value` changes are diffed
 * against the current document and re-applied surgically — typing here
 * doesn't trigger a round-trip back through React state.
 */
export const PythonEditor = forwardRef<PythonEditorHandle, PythonEditorProps>(
  function PythonEditor({ value, onChange, height = "100%", indentTab = true, readOnly = false, estensioni = [] }, ref) {
    const hostRef     = useRef<HTMLDivElement | null>(null);
    const viewRef     = useRef<EditorView | null>(null);
    // Hold the latest onChange in a ref so the listener doesn't capture a stale closure.
    const onChangeRef = useRef(onChange);
    onChangeRef.current = onChange;
    const readOnlyComp = useRef(new Compartment());

    // Build the EditorView once on mount.
    useEffect(() => {
      if (!hostRef.current) return;
      const state = EditorState.create({
        doc: value,
        extensions: [
          lineNumbers(),
          highlightActiveLine(),
          history(),
          keymap.of([
            ...defaultKeymap,
            ...historyKeymap,
            ...(indentTab ? [indentWithTab] : []),
          ]),
          python(),
          oneDark,
          ...estensioni,
          readOnlyComp.current.of(EditorState.readOnly.of(readOnly)),
          EditorView.lineWrapping,
          EditorView.theme({
            "&": { height: "100%", fontSize: "13px" },
            ".cm-scroller": { fontFamily: FONT_IDE_MONO },
            ".cm-content": { caretColor: "var(--brand-text, #e2e8f0)" },
          }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onChangeRef.current(u.state.doc.toString());
          }),
        ],
      });
      const view = new EditorView({ state, parent: hostRef.current });
      viewRef.current = view;
      return () => { view.destroy(); viewRef.current = null; };
    // Intentionally run once — props are reconciled below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    // Sync external `value` into the editor when it diverges (e.g. user
    // picks a different function from the sidebar).
    useEffect(() => {
      const view = viewRef.current;
      if (!view) return;
      const current = view.state.doc.toString();
      if (current === value) return;
      view.dispatch({
        changes: { from: 0, to: current.length, insert: value },
      });
    }, [value]);

    // Sync read-only toggle without re-creating the view.
    useEffect(() => {
      const view = viewRef.current;
      if (!view) return;
      view.dispatch({
        effects: readOnlyComp.current.reconfigure(EditorState.readOnly.of(readOnly)),
      });
    }, [readOnly]);

    useImperativeHandle(ref, () => ({
      insertAtCursor: (text: string) => {
        const view = viewRef.current;
        if (!view) return;
        const { from, to } = view.state.selection.main;
        view.dispatch({ changes: { from, to, insert: text }, selection: { anchor: from + text.length } });
        view.focus();
      },
      focus: () => viewRef.current?.focus(),
      vaiARiga: (riga: number) => {
        const view = viewRef.current;
        if (!view) return;
        const n = Math.min(Math.max(1, riga), view.state.doc.lines);
        const pos = view.state.doc.line(n).from;
        view.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: "center" }) });
        view.focus();
      },
    }), []);

    return (
      <div
        ref={hostRef}
        style={{
          height,
          width: "100%",
          minHeight: 0,
          background: "#282c34" /* fixed-colour */, // matches one-dark
          border: "1px solid var(--brand-surface-2, #334155)",
          borderRadius: 4,
          overflow: "hidden",
        }}
      />
    );
  }
);
