import { useEffect, useState } from "react";
import { leggiEtichette, testoEtichette } from "@/tag/etichetteValori";

/** The labels of the values of a tag or a member (`0=RED, 1=GREEN`). The text
 *  stays as written while the field has the focus, and is read on blur: a
 *  half-written `1=` must not vanish under the cursor. */
export function CampoEtichette({
  value,
  onChange,
  style,
  placeholder,
}: {
  value: Record<string, string> | undefined;
  onChange: (v: Record<string, string> | undefined) => void;
  style?: React.CSSProperties;
  placeholder?: string;
}) {
  const [testo, setTesto] = useState(testoEtichette(value));
  const [inModifica, setInModifica] = useState(false);
  useEffect(() => {
    if (!inModifica) setTesto(testoEtichette(value));
  }, [value, inModifica]);
  return (
    <input
      style={style}
      value={testo}
      placeholder={placeholder}
      spellCheck={false}
      onFocus={() => setInModifica(true)}
      onChange={(e) => setTesto(e.target.value)}
      onBlur={() => {
        setInModifica(false);
        onChange(leggiEtichette(testo));
      }}
    />
  );
}
