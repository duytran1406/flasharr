// Lucian UX/UI Prompt #385 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#385
// prettier-ignore
const LAND = [
    [[-168, 66], [-140, 70], [-100, 72], [-80, 73], [-62, 60], [-55, 50], [-66, 44], [-75, 35], [-81, 25], [-97, 18], [-90, 15], [-83, 9], [-78, 8], [-105, 22], [-117, 32], [-124, 40], [-125, 50], [-135, 58], [-150, 60], [-165, 62]],
    [[-55, 60], [-45, 60], [-20, 70], [-20, 80], [-60, 82], [-70, 77]],
    [[-80, 10], [-72, 12], [-60, 10], [-50, 0], [-35, -6], [-40, -22], [-48, -28], [-58, -38], [-65, -55], [-74, -50], [-72, -30], [-70, -18], [-81, -5]],
    [[-10, 36], [-9, 44], [0, 50], [5, 54], [8, 58], [5, 62], [15, 69], [30, 71], [60, 70], [80, 73], [110, 77], [140, 72], [180, 68], [170, 60], [160, 55], [142, 46], [130, 42], [122, 40], [121, 30], [110, 20], [106, 10], [100, 13], [98, 8], [92, 22], [80, 15], [77, 8], [72, 20], [66, 25], [57, 26], [58, 22], [52, 17], [43, 13], [35, 28], [35, 33], [36, 36], [27, 37], [26, 40], [23, 36], [20, 40], [15, 38], [12, 44], [8, 44], [3, 43], [-5, 36]],
    [[-17, 21], [-10, 30], [-6, 35], [10, 37], [20, 33], [32, 31], [35, 28], [43, 12], [51, 12], [40, -15], [35, -25], [20, -35], [12, -18], [9, 0], [-8, 5], [-17, 14]],
    [[113, -22], [122, -17], [130, -12], [137, -12], [142, -11], [146, -19], [153, -26], [150, -37], [141, -38], [135, -34], [129, -32], [115, -34]],
    [[-6, 50], [2, 51], [0, 58], [-6, 58]], [[130, 31], [141, 36], [142, 43], [140, 41], [135, 34]], [[44, -25], [50, -16], [49, -12], [43, -17]],
    [[109, -3], [117, -4], [119, 2], [116, 6], [109, 2]], [[95, 5], [106, -6], [103, -5], [98, 2]], [[172, -34], [178, -38], [174, -41], [167, -46], [170, -44]]
  ];

function inPolygon(x: number, y: number, polygon: number[][]) {
  let inside = false;
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    if (
      polygon[i][1] > y !== polygon[j][1] > y &&
      x <
        ((polygon[j][0] - polygon[i][0]) * (y - polygon[i][1])) / (polygon[j][1] - polygon[i][1]) +
          polygon[i][0]
    )
      inside = !inside;
  }
  return inside;
}

// Sample once, not on every frame or every search. Rotate the unit vectors at draw time.
type Point = [number, number, number];
let landPoints: Point[] | undefined;
export function globePoints(): readonly Point[] {
  if (landPoints) return landPoints;
  const points: Point[] = [];
  const angle = Math.PI * (3 - Math.sqrt(5));
  for (let i = 0; i < 6400; i++) {
    const y = 1 - ((i + 0.5) / 6400) * 2;
    const latitude = (Math.asin(y) * 180) / Math.PI;
    const longitude = (((angle * i * 180) / Math.PI) % 360) - 180;
    if (latitude < -68 || LAND.some((polygon) => inPolygon(longitude, latitude, polygon))) {
      const r = Math.sqrt(1 - y * y);
      const lon = (longitude * Math.PI) / 180;
      points.push([r * Math.sin(lon), y, r * Math.cos(lon)]);
    }
  }
  landPoints = points;
  return points;
}
