import type { Rect } from "./window-manager";

export function cell(
  area: Rect,
  column: number,
  columns: number,
  row = 0,
  rows = 1,
): Rect {
  const x = Math.round((area.width * column) / columns);
  const y = Math.round((area.height * row) / rows);
  return {
    x: area.x + x,
    y: area.y + y,
    width: Math.round((area.width * (column + 1)) / columns) - x,
    height: Math.round((area.height * (row + 1)) / rows) - y,
  };
}

export function columnAt(area: Rect, x: number, weights: number[]): Rect {
  const total = weights.reduce((sum, weight) => sum + weight, 0);
  let sum = 0;
  let left = 0;
  for (const weight of weights) {
    sum += weight;
    const right = Math.round((area.width * sum) / total);
    if (x < area.x + right || sum === total) {
      return { ...area, x: area.x + left, width: right - left };
    }
    left = right;
  }
  return area;
}

export class Shake {
  private direction = 0;
  private turns = 0;
  private x = 0;
  private y = 0;
  private start = -1;

  public move(x: number, y: number, at: number): void {
    if (this.ready()) return;
    if (
      this.start < 0 ||
      at < this.start ||
      at - this.start > 850 ||
      Math.abs(y - this.y) > 65
    ) {
      this.x = x;
      this.y = y;
      this.start = at;
      this.direction = 0;
      this.turns = 0;
      return;
    }
    const distance = x - this.x;
    const direction = Math.sign(distance);
    if (direction !== this.direction) {
      if (Math.abs(distance) < 48) return;
      if (this.direction !== 0) this.turns++;
      this.direction = direction;
    }
    this.x = x;
  }

  public ready(): boolean {
    return this.turns >= 3;
  }
}
