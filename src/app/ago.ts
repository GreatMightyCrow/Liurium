// English words to match the UI; a tooltip gives the full date in the system format.
const relative = new Intl.RelativeTimeFormat("en", { numeric: "auto" });

export function ago(date: Date, now: Date): string {
  const minutes = Math.round((date.getTime() - now.getTime()) / 60000);
  if (Math.abs(minutes) < 60) {
    return relative.format(minutes, "minute");
  }
  const hours = Math.round(minutes / 60);
  if (Math.abs(hours) < 24) {
    return relative.format(hours, "hour");
  }
  return relative.format(Math.round(hours / 24), "day");
}
