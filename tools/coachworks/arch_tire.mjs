// Keep the stock slick's bead and width on the same rim. Extend only its sidewall.
import {Drawing} from './mesh.mjs';
import {tire} from './wheels.mjs';

const drawing = new Drawing();
tire(drawing, 0, 0.138);
await drawing.write('tall-slick', process.argv[2]);
