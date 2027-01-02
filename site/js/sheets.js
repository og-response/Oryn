import { MARK } from './icons.js';

const STRIDE = 12;
const EYE = 1500;
const TAU = Math.PI * 2;

const VERTEX = `#version 300 es
layout(location=0) in vec2 corner;
layout(location=1) in vec4 place;
layout(location=2) in vec4 turn;
layout(location=3) in vec4 tint;
uniform vec3 view;
out vec2 at;
out vec3 color;
out float shade;
out float ink;
mat3 about(vec3 a){
  vec3 s=sin(a),c=cos(a);
  return mat3(c.z,s.z,0.,-s.z,c.z,0.,0.,0.,1.)*mat3(c.y,0.,-s.y,0.,1.,0.,s.y,0.,c.y)*mat3(1.,0.,0.,0.,c.x,s.x,0.,-s.x,c.x);
}
void main(){
  mat3 r=about(turn.xyz);
  float bend=corner.y*corner.y*.16;
  vec3 p=r*vec3(corner*vec2(.78,1.),bend)*place.w+place.xyz;
  float w=(view.z-p.z)/view.z;
  gl_Position=vec4((p.x-view.x*.5)/(view.x*.5),-(p.y-view.y*.5)/(view.y*.5),clamp(-p.z/2400.,-1.,1.)*w,w);
  vec3 n=r*vec3(0.,0.,1.);
  float face=abs(dot(n,normalize(vec3(-.35,-.75,.6))));
  shade=pow(face,.75)*1.15;
  at=corner; color=tint.rgb; ink=turn.w;
}`;

const FRAGMENT = `#version 300 es
precision mediump float;
in vec2 at; in vec3 color; in float shade; in float ink;
out vec4 result;
float box(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
void main(){
  vec2 p=at*vec2(.78,1.);
  float d=box(p,vec2(.78,1.),.17);
  float e=fwidth(d);
  float a=smoothstep(e*.5,-e*.5,d);
  if(a<.25) discard;
  float row=abs(fract((p.y+.28)*2.6)-.5);
  float line=smoothstep(.17,.11,row)*step(-.42,p.y)*step(p.y,.66)*step(abs(p.x),p.y>.3?.1:.46);
  vec3 c=mix(color,mix(color,vec3(.1,.13,.35),.5),line*ink);
  c*=mix(vec3(.46,.52,.94),vec3(1.),clamp(shade,0.,1.));
  result=vec4(c*a,a);
}`;

const ease = (x) => x * x * (3 - 2 * x);
const square = (x) => Math.sign(x) * Math.abs(x) ** 0.7;
const clamp = (x) => Math.min(1, Math.max(0, x));
const hash = (number) => {
  const wave = Math.sin(number * 127.1 + 11.7) * 43758.5453;
  return wave - Math.floor(wave);
};
export const color = (hex) => [1, 3, 5].map((start) => parseInt(hex.slice(start, start + 2), 16) / 255);

class Layer {
  constructor(canvas, count) {
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: true, premultipliedAlpha: true, powerPreference: 'low-power' });
    if (!gl) throw new Error('no WebGL 2');
    Object.assign(this, { canvas, gl });
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    this.view = gl.getUniformLocation(program, 'view');
    const corners = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, corners);
    const strip = [];
    for (let row = 0; row < 4; row += 1) {
      const [top, bottom] = [row / 2 - 1, (row + 1) / 2 - 1];
      strip.push(-1, top, 1, top, -1, bottom, 1, top, 1, bottom, -1, bottom);
    }
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(strip), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, count * STRIDE * 4, gl.DYNAMIC_DRAW);
    [1, 2, 3].forEach((slot, index) => {
      gl.enableVertexAttribArray(slot);
      gl.vertexAttribPointer(slot, 4, gl.FLOAT, false, STRIDE * 4, index * 16);
      gl.vertexAttribDivisor(slot, 1);
    });
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  fit(width, height, density) {
    this.canvas.width = Math.round(width * density);
    this.canvas.height = Math.round(height * density);
    this.gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    this.gl.uniform3f(this.view, width, height, EYE);
  }

  draw(data, count) {
    const { gl } = this;
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (!count) return;
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, data.subarray(0, count * STRIDE));
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 24, count);
  }
}

const markPoints = (count) => {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d');
  const shape = new Path2D(MARK);
  const inside = [];
  for (let y = 190; y < 800; y += 7) for (let x = 205; x < 818; x += 7) if (context.isPointInPath(shape, x, y)) inside.push([(x - 511.5) / 308.5, (y - 494.5) / 308.5]);
  return Array.from({ length: count }, (_, index) => inside[Math.floor((index * 0.61803398875 % 1) * inside.length)]);
};

export class Sheets {
  constructor(back, front, count) {
    Object.assign(this, { count, time: 0, scroll: scrollY, pointer: [-9999, -9999], push: 0, lit: null, themes: [[1, 1, 1], [1, 1, 1]] });
    this.layers = [new Layer(back, count), new Layer(front, count)];
    this.data = this.layers.map(() => new Float32Array(count * STRIDE));
    this.seeds = Array.from({ length: count }, (_, index) => [1, 2, 3, 4, 5].map((salt) => hash(index * salt + salt * 91)));
    this.mark = markPoints(count);
    this.glow = new Float32Array(count);
    this.kinds = ['#f26d5f', '#4e95f4', '#37b36d', '#a581fb', '#ef6ea3', '#d79f38', '#3fb3c1'].map(color);
    this.still = matchMedia('(prefers-reduced-motion: reduce)');
  }

  fit(anchors) {
    this.anchors = anchors;
    this.width = document.documentElement.clientWidth;
    this.height = innerHeight;
    const density = Math.min(devicePixelRatio, this.width < 700 ? 2 : 1.75);
    for (const layer of this.layers) layer.fit(this.width, this.height, density);
    this.unit = this.width < 700 ? 9 : 13;
  }

  light(found, total) {
    const wanted = found ? Math.min(this.count, Math.ceil((found.length / total) * this.count)) : 0;
    this.lit = new Set(Array.from({ length: wanted }, (_, index) => Math.floor(((index * 0.7548776662) % 1) * this.count)));
  }

  burst() {
    this.push = 1;
  }

  ring(i, out) {
    const { x, y, w, h } = this.anchors.hero;
    const [a, b, c, d] = this.seeds[i];
    const turn = a * TAU + this.time * 0.045;
    const angle = turn + 0.43 * Math.sin(2 * turn + 0.9);
    const band = (b - 0.5) * 2;
    const small = this.width < 700;
    const rx = w * (small ? 0.56 : 0.585);
    const ry = h * (small ? 0.53 : 0.56);
    const twist = angle * 0.5 + this.time * 0.05;
    const wide = Math.min(92, w * 0.085) * band * (1 + 0.3 * Math.sin(3 * angle + 1));
    const reach = 1 + (Math.cos(twist) * wide) / rx;
    const lift = Math.sin(twist) * wide;
    const [px, py] = [square(Math.cos(angle)) * rx * reach, square(Math.sin(angle)) * ry * reach + lift * 0.5];
    const lean = -0.06;
    out[0] = x + w / 2 + px * Math.cos(lean) - py * Math.sin(lean);
    out[1] = y + h * 0.6 + px * Math.sin(lean) + py * Math.cos(lean);
    out[2] = Math.sin(angle) * (small ? 150 : 300) + lift * 0.6 + (c - 0.5) * 50;
    out[3] = 1.15 * Math.sin(twist) + (c - 0.5) * 0.9;
    out[4] = angle * 0.5 + (d - 0.5) * 0.9;
    out[5] = angle + Math.PI / 2 + lean + (d - 0.5) * 0.7;
    out[6] = this.unit * (0.75 + c * 0.75);
  }

  halves(i, out) {
    const { x, y, w, h } = this.anchors.panes;
    const [a, b, c, d] = this.seeds[i];
    const right = i % 2;
    const flow = (a * 2.3 - 1.15) * 1.15;
    const moving = d < 0.16 + this.push * 0.34;
    const radius = h * 0.66;
    const side = right ? 1 : -1;
    const middle = x + w / 2;
    if (moving) {
      const step = (a + this.time * (0.05 + this.push * 0.12)) % 1;
      out[0] = middle + (step - 0.5) * w * 1.18;
      out[1] = y + 34 - Math.sin(step * Math.PI) * 62 + (b - 0.5) * 40;
      out[2] = -220 + c * 130;
      out[3] = 0.5 + step * 6;
      out[4] = step * 9 + c * 3;
      out[5] = c * 2;
    } else {
      const curve = Math.cos(flow);
      out[0] = middle + side * (w * 0.5 - h * 0.28 + curve * radius * 0.72 + (b - 0.5) * 96 * (0.5 + curve));
      out[1] = y + h * 0.5 + Math.sin(flow) * radius * 0.94 + side * 34;
      out[2] = -240 + curve * 60 + (c - 0.5) * 80;
      out[3] = flow * 0.8 + (c - 0.5) * 0.5 + 0.2 * Math.sin(this.time * 0.6 + a * 9);
      out[4] = side * (0.6 + 0.3 * b) + 0.15 * Math.sin(this.time * 0.5 + b * 9);
      out[5] = side * flow + (d - 0.5) * 0.5;
    }
    out[6] = this.unit * (0.75 + c * 0.7);
  }

  field(i, out) {
    const { y, h } = this.anchors.search;
    const [, , c, d] = this.seeds[i];
    const columns = Math.round(Math.sqrt(this.count * (this.width * 1.5) / (h * 1.7)));
    const rows = Math.ceil(this.count / columns);
    const [column, row] = [i % columns, Math.floor(i / columns)];
    const glow = this.glow[i];
    const depth = -420 - 240 * Math.sin(column * 0.16 + row * 0.1 + this.time * 0.22) * (1 - glow);
    const spread = 1 - depth / EYE;
    out[0] = this.width / 2 + ((column + 0.5) / columns - 0.5) * this.width * 1.08 * spread + (c - 0.5) * 12;
    out[1] = y + h * 0.5 + ((row + 0.5) / rows - 0.5) * h * 1.34 + (d - 0.5) * 12 - glow * 8;
    out[2] = depth + (-120 - depth) * glow;
    out[3] = (1 - glow) * (0.75 + 0.25 * Math.sin(this.time * 0.5 + column * 0.2));
    out[4] = (1 - glow) * 0.45;
    out[5] = -0.16 * (1 - glow);
    out[6] = this.unit * (0.95 + glow * 0.55);
  }

  wave(i, out) {
    const { y, h } = this.anchors.themes;
    const [a, b, c, d] = this.seeds[i];
    const across = (a + this.time * 0.006) % 1;
    const angle = across * 6.6 + 0.6;
    const band = (b - 0.5) * 170;
    const twist = across * 7 + this.time * 0.08;
    out[0] = (across * 1.3 - 0.15) * this.width;
    out[1] = y + h * 0.5 + Math.sin(angle) * h * 0.64 + Math.cos(twist) * band;
    out[2] = -260 + Math.sin(twist) * band;
    out[3] = twist + (c - 0.5) * 0.6;
    out[4] = 0.35 + (d - 0.5) * 0.7;
    out[5] = Math.cos(angle) * 0.5 + (c - 0.5) * 0.5;
    out[6] = this.unit * (0.8 + c * 0.7);
  }

  piles(i, out) {
    const { y, h } = this.anchors.tools;
    const [a, b, c, d] = this.seeds[i];
    const side = i % 2 ? 1 : -1;
    const edge = this.width / 2 + 34;
    out[0] = this.width / 2 + side * (edge + 22 * Math.sin(a * 11 + this.time * 0.15) - b * 64) * 1.16;
    out[1] = y + (a * 1.3 - 0.15) * h + Math.sin(this.time * 0.3 + b * 9) * 5;
    out[2] = -250 + (c - 0.5) * 60;
    out[3] = 0.55 + (c - 0.5) * 0.5;
    out[4] = side * 0.3 + (d - 0.5) * 0.3;
    out[5] = side * 0.18 + (b - 0.5) * 0.35;
    out[6] = this.unit * (1 + c * 0.6);
  }

  logo(i, out) {
    const { x, y, w, h } = this.anchors.finish;
    const [, , c, d] = this.seeds[i];
    const [px, py] = this.mark[i];
    const radius = Math.min(w, h) / 2;
    const wave = Math.sin(px * 3 + py * 2 + this.time * 0.7);
    out[0] = x + w / 2 + px * radius + (c - 0.5) * 9;
    out[1] = y + h / 2 + py * radius + (d - 0.5) * 9;
    out[2] = -30 + wave * 24 + (c - 0.5) * 30;
    out[3] = 0.35 * wave + (c - 0.5) * 0.5;
    out[4] = 0.35 * Math.cos(px * 4 + this.time * 0.5) + (d - 0.5) * 0.5;
    out[5] = Math.atan2(py, px) + Math.PI / 2 + (c - 0.5) * 0.8;
    out[6] = this.unit * (0.78 + d * 0.45);
  }

  paper(scene, i) {
    const [, b, c, d] = this.seeds[i];
    const kind = this.kinds[Math.floor(b * this.kinds.length)];
    const white = [0.97, 0.98, 1];
    if (scene === 'search') {
      const glow = this.glow[i];
      return [0.15 + 0.82 * glow, 0.16 + 0.82 * glow, 0.3 + 0.7 * glow];
    }
    if (scene === 'themes') return c < 0.5 ? this.themes[0] : this.themes[1];
    if (scene === 'tools') return d < 0.22 ? kind : c < 0.5 ? [0.3, 0.5, 1] : [0.52, 0.68, 1];
    return d < 0.17 ? kind : white;
  }

  stage(scroll) {
    const center = scroll + this.height / 2;
    const names = Object.keys(this.anchors);
    const spots = names.map((name) => this.anchors[name].y + this.anchors[name].h / 2);
    const next = spots.findIndex((spot) => spot > center);
    if (next === 0) return [names[0], names[0], 0];
    if (next < 0) return [names.at(-1), names.at(-1), 0];
    const way = (center - spots[next - 1]) / (spots[next] - spots[next - 1]);
    return [names[next - 1], names[next], clamp((way - 0.2) / 0.6)];
  }

  frame(step) {
    if (!this.anchors) return;
    if (!this.still.matches) this.time += step;
    this.push = Math.max(0, this.push - step * 0.55);
    this.scroll = scrollY;
    const [from, to, mix] = this.stage(this.scroll);
    const makers = { hero: this.ring, panes: this.halves, search: this.field, themes: this.wave, tools: this.piles, finish: this.logo };
    const [one, two] = [new Float32Array(7), new Float32Array(7)];
    const counts = [0, 0];
    const melt = 1 - Math.exp(-step * 7);
    for (let i = 0; i < this.count; i += 1) {
      this.glow[i] += ((this.lit?.has(i) ? 1 : 0) - this.glow[i]) * melt;
      const late = this.seeds[i][4] * 0.45;
      const way = ease(clamp((mix - late) / 0.55));
      if (way < 1) makers[from].call(this, i, one);
      if (way > 0) makers[to].call(this, i, two);
      if (way === 1) one.set(two);
      else if (way > 0) {
        for (let k = 0; k < 7; k += 1) one[k] += (two[k] - one[k]) * way;
        const arc = Math.sin(way * Math.PI);
        one[0] += arc * (this.seeds[i][1] - 0.5) * 260;
        one[2] -= arc * 160;
        one[3] += arc * 2.4;
      }
      const top = one[1] - this.scroll;
      if (top < -this.height * 0.4 || top > this.height * 1.4) continue;
      const near = Math.hypot(one[0] - this.pointer[0], top - this.pointer[1]);
      const nudge = near < 130 ? (1 - near / 130) ** 2 : 0;
      const layer = one[2] > 0 ? 1 : 0;
      const data = this.data[layer];
      const at = counts[layer] * STRIDE;
      counts[layer] += 1;
      const [p, q] = [this.paper(from, i), this.paper(to, i)];
      data[at] = one[0] + (one[0] - this.pointer[0]) * nudge * 0.5;
      data[at + 1] = top + (top - this.pointer[1]) * nudge * 0.5;
      data[at + 2] = one[2] + (layer ? nudge * 60 : 0);
      data[at + 3] = one[6];
      data[at + 4] = one[3] + nudge;
      data[at + 5] = one[4];
      data[at + 6] = one[5];
      data[at + 7] = 0.55;
      for (let k = 0; k < 3; k += 1) data[at + 8 + k] = p[k] + (q[k] - p[k]) * way;
      data[at + 11] = 1;
    }
    this.layers.forEach((layer, index) => layer.draw(this.data[index], counts[index]));
  }
}
