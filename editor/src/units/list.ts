/**
 * The units of measure of SWS: a copy of `tests/fixtures/units.json`, the
 * list that the runtime reads too (`hmi-core/src/units.rs`). Vite does not
 * serve files out of `src/`, so the list is here twice; `tests/units.test.ts`
 * says if the two are not the same. Change the JSON, then this copy.
 */

export interface UnitDef {
  symbol: string;
  base: string;
  factor: number;
}

export interface UnitGroup {
  key: string;
  it: string;
  en: string;
  units: UnitDef[];
}

export const PREFIXABLE: readonly string[] = ["Wh", "VAh", "varh", "Ah", "W", "VA", "var", "J", "cal", "g", "l", "L", "m", "Pa", "V", "A", "Hz", "B", "bit/s"];

export const INTEGRAL: readonly string[] = ["W", "VA", "var", "A"];

export const UNIT_GROUPS: readonly UnitGroup[] = [
  { key: "power", it: "Potenza", en: "Power", units: [
    { symbol: "W", base: "W", factor: 1 },
    { symbol: "kW", base: "W", factor: 1000 },
    { symbol: "MW", base: "W", factor: 1000000 },
    { symbol: "mW", base: "W", factor: 0.001 },
    { symbol: "VA", base: "VA", factor: 1 },
    { symbol: "kVA", base: "VA", factor: 1000 },
    { symbol: "MVA", base: "VA", factor: 1000000 },
    { symbol: "var", base: "var", factor: 1 },
    { symbol: "kvar", base: "var", factor: 1000 },
    { symbol: "Mvar", base: "var", factor: 1000000 },
    { symbol: "CV", base: "W", factor: 735.49875 },
    { symbol: "HP", base: "W", factor: 745.69987158227 },
  ] },
  { key: "energy", it: "Energia", en: "Energy", units: [
    { symbol: "Wh", base: "Wh", factor: 1 },
    { symbol: "kWh", base: "Wh", factor: 1000 },
    { symbol: "MWh", base: "Wh", factor: 1000000 },
    { symbol: "GWh", base: "Wh", factor: 1000000000 },
    { symbol: "VAh", base: "VAh", factor: 1 },
    { symbol: "kVAh", base: "VAh", factor: 1000 },
    { symbol: "varh", base: "varh", factor: 1 },
    { symbol: "kvarh", base: "varh", factor: 1000 },
    { symbol: "J", base: "J", factor: 1 },
    { symbol: "kJ", base: "J", factor: 1000 },
    { symbol: "MJ", base: "J", factor: 1000000 },
    { symbol: "cal", base: "cal", factor: 1 },
    { symbol: "kcal", base: "cal", factor: 1000 },
  ] },
  { key: "voltage", it: "Tensione", en: "Voltage", units: [
    { symbol: "V", base: "V", factor: 1 },
    { symbol: "mV", base: "V", factor: 0.001 },
    { symbol: "kV", base: "V", factor: 1000 },
  ] },
  { key: "current", it: "Corrente", en: "Current", units: [
    { symbol: "A", base: "A", factor: 1 },
    { symbol: "mA", base: "A", factor: 0.001 },
    { symbol: "kA", base: "A", factor: 1000 },
    { symbol: "Ah", base: "Ah", factor: 1 },
    { symbol: "mAh", base: "Ah", factor: 0.001 },
  ] },
  { key: "frequency", it: "Frequenza e giri", en: "Frequency and speed of rotation", units: [
    { symbol: "Hz", base: "Hz", factor: 1 },
    { symbol: "kHz", base: "Hz", factor: 1000 },
    { symbol: "MHz", base: "Hz", factor: 1000000 },
    { symbol: "rpm", base: "rpm", factor: 1 },
  ] },
  { key: "temperature", it: "Temperatura", en: "Temperature", units: [
    { symbol: "°C", base: "°C", factor: 1 },
    { symbol: "°F", base: "°F", factor: 1 },
    { symbol: "K", base: "K", factor: 1 },
  ] },
  { key: "pressure", it: "Pressione", en: "Pressure", units: [
    { symbol: "Pa", base: "Pa", factor: 1 },
    { symbol: "kPa", base: "Pa", factor: 1000 },
    { symbol: "MPa", base: "Pa", factor: 1000000 },
    { symbol: "bar", base: "Pa", factor: 100000 },
    { symbol: "mbar", base: "Pa", factor: 100 },
    { symbol: "psi", base: "Pa", factor: 6894.757293168 },
    { symbol: "mmH₂O", base: "mmH₂O", factor: 1 },
  ] },
  { key: "flow", it: "Portata", en: "Flow", units: [
    { symbol: "m³/h", base: "m³/h", factor: 1 },
    { symbol: "m³/s", base: "m³/s", factor: 1 },
    { symbol: "l/h", base: "l/h", factor: 1 },
    { symbol: "l/min", base: "l/min", factor: 1 },
    { symbol: "l/s", base: "l/s", factor: 1 },
    { symbol: "kg/h", base: "kg/h", factor: 1 },
    { symbol: "t/h", base: "t/h", factor: 1 },
  ] },
  { key: "volume", it: "Volume", en: "Volume", units: [
    { symbol: "m³", base: "m³", factor: 1 },
    { symbol: "l", base: "l", factor: 1 },
    { symbol: "ml", base: "l", factor: 0.001 },
    { symbol: "hl", base: "l", factor: 100 },
  ] },
  { key: "mass", it: "Massa", en: "Mass", units: [
    { symbol: "g", base: "g", factor: 1 },
    { symbol: "mg", base: "g", factor: 0.001 },
    { symbol: "kg", base: "g", factor: 1000 },
    { symbol: "t", base: "t", factor: 1 },
  ] },
  { key: "length", it: "Lunghezza", en: "Length", units: [
    { symbol: "m", base: "m", factor: 1 },
    { symbol: "mm", base: "m", factor: 0.001 },
    { symbol: "cm", base: "cm", factor: 1 },
    { symbol: "km", base: "m", factor: 1000 },
  ] },
  { key: "speed", it: "Velocità", en: "Speed", units: [
    { symbol: "m/s", base: "m/s", factor: 1 },
    { symbol: "m/min", base: "m/min", factor: 1 },
    { symbol: "km/h", base: "km/h", factor: 1 },
  ] },
  { key: "time", it: "Tempo", en: "Time", units: [
    { symbol: "s", base: "s", factor: 1 },
    { symbol: "ms", base: "s", factor: 0.001 },
    { symbol: "min", base: "min", factor: 1 },
    { symbol: "h", base: "h", factor: 1 },
    { symbol: "d", base: "d", factor: 1 },
  ] },
  { key: "ratio", it: "Percentuale e rapporto", en: "Percentage and ratio", units: [
    { symbol: "%", base: "%", factor: 1 },
    { symbol: "‰", base: "‰", factor: 1 },
    { symbol: "ppm", base: "ppm", factor: 1 },
    { symbol: "%RH", base: "%RH", factor: 1 },
  ] },
  { key: "data", it: "Dati", en: "Data", units: [
    { symbol: "B", base: "B", factor: 1 },
    { symbol: "kB", base: "B", factor: 1000 },
    { symbol: "MB", base: "B", factor: 1000000 },
    { symbol: "GB", base: "B", factor: 1000000000 },
    { symbol: "bit/s", base: "bit/s", factor: 1 },
    { symbol: "kbit/s", base: "bit/s", factor: 1000 },
    { symbol: "Mbit/s", base: "bit/s", factor: 1000000 },
  ] },
  { key: "light", it: "Luce e irraggiamento", en: "Light and irradiance", units: [
    { symbol: "W/m²", base: "W/m²", factor: 1 },
    { symbol: "lx", base: "lx", factor: 1 },
  ] },
  { key: "other", it: "Altro", en: "Other", units: [
    { symbol: "pH", base: "pH", factor: 1 },
    { symbol: "µS/cm", base: "µS/cm", factor: 1 },
    { symbol: "dB", base: "dB", factor: 1 },
    { symbol: "N", base: "N", factor: 1 },
    { symbol: "kN", base: "N", factor: 1000 },
    { symbol: "Nm", base: "Nm", factor: 1 },
    { symbol: "°", base: "°", factor: 1 },
    { symbol: "pz", base: "pz", factor: 1 },
  ] },
];
