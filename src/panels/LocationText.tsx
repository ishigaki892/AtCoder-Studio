import { useMemo } from "react";
import { splitLocations, type Location } from "./logLinks";

// 場所（ファイル名:行:列）を開く。作業領域の外などで開けない場所は、呼び出し側が理由を示す
export type OpenLocation = (file: string, line: number, column: number | null) => void;

// 場所は、押すとエディタで開く
export function LocationButton({
  location,
  children,
  onOpen,
}: {
  location: Location;
  children: string;
  onOpen: OpenLocation;
}) {
  return (
    <button
      type="button"
      className="location-link"
      title="エディタで開く"
      onClick={() => onOpen(location.file, location.line, location.column)}
    >
      {children}
    </button>
  );
}

// これより長い文字列では、場所を探さずにそのまま出す（ボタンが多くなりすぎないように）
const LIMIT = 100_000;

// 文字列の中の場所を、押せるようにして並べる
export function LocationText({ text, onOpen }: { text: string; onOpen: OpenLocation }) {
  const segments = useMemo(() => (text.length <= LIMIT ? splitLocations(text) : [{ text }]), [text]);
  return segments.map((segment, index) =>
    segment.location ? (
      <LocationButton key={index} location={segment.location} onOpen={onOpen}>
        {segment.text}
      </LocationButton>
    ) : (
      segment.text
    ),
  );
}
