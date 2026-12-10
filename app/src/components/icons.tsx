/*
 * The app's icons: small line drawings, made for it, that take the colour of
 * the text around them.
 */

const PATHS = {
  photo: "M2.5 3.5h11v9h-11zM2.8 11l3.2-3 2.4 2 2-1.6 2.8 2.4M5.4 6.4v.1",
  shapes: "M5 13.5a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.5 2.5h5v5h-5zM9.2 13.5l2.4-4.3 2.4 4.3z",
  text: "M3 4.5V3h10v1.5M8 3v10M6 13h4",
  pencil: "M2.8 13.2l.6-2.7 7.2-7.2 2.1 2.1-7.2 7.2zM9.5 4.4l2.1 2.1",
  layers: "M8 2.2l6 3-6 3-6-3zM2 8.1l6 3 6-3M2 11l6 3 6-3",
  flat: "M2 8.5l6-3 6 3-6 3zM2 8.5v2l6 3 6-3v-2",
  cylinder: "M3.5 4c0 1 2 1.8 4.5 1.8S12.5 5 12.5 4 10.5 2.2 8 2.2 3.5 3 3.5 4zM3.5 4v8c0 1 2 1.8 4.5 1.8s4.5-.8 4.5-1.8V4",
  tumbler: "M3 3.6c0 .9 2.2 1.6 5 1.6s5-.7 5-1.6S10.8 2 8 2 3 2.7 3 3.6zM3 3.6l1.6 8.9c.1.8 1.6 1.4 3.4 1.4s3.3-.6 3.4-1.4L13 3.6",
  warning: "M8 2.4l6.2 10.8H1.8zM8 6.4v3.4M8 11.6v.1",
  info: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12zM8 7.2V11M8 5v.1",
  check: "M3 8.6l3.2 3L13 4.6",
  close: "M4 4l8 8M12 4l-8 8",
  "chevron-right": "M6 3.5L10.5 8 6 12.5",
  "chevron-left": "M10 3.5L5.5 8l4.5 4.5",
  "chevron-down": "M3.5 6L8 10.5 12.5 6",
  plus: "M8 3v10M3 8h10",
  minus: "M3 8h10",
  trash: "M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5M6.8 7v4M9.2 7v4",
  folder: "M2 4.2h4l1.5 1.6H14v6.7H2z",
  "turn-right": "M12.6 8a4.6 4.6 0 1 1-1.4-3.3M11.6 1.8v3.1H8.5",
  "turn-left": "M3.4 8a4.6 4.6 0 1 0 1.4-3.3M4.4 1.8v3.1h3.1",
  "zoom-in": "M7 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM10 10l3.5 3.5M7 5.2v3.6M5.2 7h3.6",
  "zoom-out": "M7 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM10 10l3.5 3.5M5.2 7h3.6",
  fit: "M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10",
  crop: "M4.5 1.5v10h10M1.5 4.5h10v10",
  brush: "M13.6 2.4L7 9M5.6 9.2c1.2 0 2 .8 2 2 0 1.6-1.8 2.6-4.8 2.4.8-.8.6-1.4.6-2.4 0-1.2 1-2 2.2-2z",
  gear: "M8 10.2a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.4zM8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M3.6 12.4l1.2-1.2M11.2 4.8l1.2-1.2",
  book: "M3 12V4A1.5 1.5 0 0 1 4.5 2.5H13v8H4.5A1.5 1.5 0 0 0 3 12zm0 0a1.5 1.5 0 0 0 1.5 1.5H13M6 5.5h4",
  card: "M2.5 3.5h11v9h-11zM2.5 6.5h11M2.5 9.5h11M6.2 3.5v9M9.8 3.5v9",
  list: "M2.4 4l1.2 1.2L6 2.9M2.4 8.6l1.2 1.2L6 7.5M2.6 13h2.6M8 4.2h5.5M8 8.8h5.5M8 13h5.5",
  export: "M8 10V2.6M5 5.4l3-3 3 3M2.5 10v3.5h11V10",
  eye: "M1.8 8s2.3-4.2 6.2-4.2S14.2 8 14.2 8 11.9 12.2 8 12.2 1.8 8 1.8 8zM8 9.8a1.8 1.8 0 1 0 0-3.6 1.8 1.8 0 0 0 0 3.6z",
  compare: "M8 1.8v12.4M2.5 4h3.7v8H2.5zM9.8 4h3.7v8H9.8z",
  corners: "M2.5 5.5v-3h3M10.5 2.5h3v3M13.5 10.5v3h-3M5.5 13.5h-3v-3M5 5l6 .8.6 5.6L4.6 11z",
  reset: "M3.2 8a4.8 4.8 0 1 1 1.5 3.5M3 12.6V9.4h3.2",
} as const;

export type IconName = keyof typeof PATHS;

/** One of the app's icons. It is decoration: what it stands beside says what it means. */
export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d={PATHS[name]} />
    </svg>
  );
}
