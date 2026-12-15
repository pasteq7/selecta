<script lang="ts">
  import { onMount } from 'svelte';
  // Theater's other idle backdrops (aurora, soft glow, starfield, water): small GPU shaders sharing one runner.
  // Same rules as the smoke: reduced resolution (per kind), 30 fps, everything glides (bands are smoothed, clocks integrated).
  // speed scales the clocks, intensity the brightness, reactivity how far the music moves it, scale the feature size.
  let {
    kind,
    live,
    palette = [],
    playing,
    speed: pace0 = 1,
    intensity = 1,
    reactivity = 1,
    scale = 1,
    onframe,
  }: {
    kind: 'aurora' | 'glow' | 'stars' | 'water';
    live: { bass: number; mid: number; high: number; loud: number; kick: number; lift: number };
    palette?: number[][];
    playing: boolean;
    speed?: number;
    intensity?: number;
    reactivity?: number;
    scale?: number;
    /** Called after each frame drawn, so slow changes around the effect can share its frames. */
    onframe?: (now: number) => void;
  } = $props();
  let canvas: HTMLCanvasElement;
  let tint = [139, 92, 246],
    tint2 = [90, 60, 160];
  $effect(() => {
    if (palette.length >= 2) {
      tint = palette[0];
      tint2 = palette[1];
    } else if (palette.length === 1) {
      tint = palette[0];
      tint2 = palette[0];
    }
  });
  const HEAD = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform vec2 R;uniform float T,B,M,H,E,L,K,G,Q;uniform vec3 C1,C2;
float hash(vec2 p){vec3 p3=fract(vec3(p.xyx)*.1031);p3+=dot(p3,p3.yzx+33.33);return fract((p3.x+p3.y)*p3.z);}
float vnoise(vec2 p){vec2 i=floor(p),f=fract(p);vec2 u=f*f*(3.-2.*f);
  return mix(mix(hash(i),hash(i+vec2(1,0)),u.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),u.x),u.y);}
`;
  const TAIL = `  col+=(hash(gl_FragCoord.xy)-.5)*.012;
  gl_FragColor=vec4(max(col,0.),1.);}`;
  const BODY = {
    // Slow curtains with bright lower edges and vertical rays; mids lift them, bass swells them.
    aurora: `void main(){
  vec2 uv=gl_FragCoord.xy/R;float asp=R.x/R.y;vec3 col=vec3(0.);
  for(int i=0;i<4;i++){float fi=float(i);
    float x=uv.x*asp*Q*(1.2+fi*.45);
    float wave=vnoise(vec2(x+T*.06*(1.+fi*.25)+fi*7.,T*.03+fi*3.))-.5+(vnoise(vec2(x*2.3-T*.05,fi*5.))-.5)*.5;
    float yc=.52+fi*.05+wave*(.3+M*.25);
    float d=uv.y-yc;
    float hh=.16+B*.14+L*.08+fi*.03;
    float s=smoothstep(-.035,.012,d)*exp(-max(d,0.)/hh);
    float ray=.55+.45*vnoise(vec2(x*9.+fi*11.,T*.12+fi));
    col+=mix(C2,C1,clamp(fi/3.+H*.35,0.,1.))*s*ray*(.16+E*.3+B*.2);
  }
  col*=smoothstep(.0,.25,uv.y)*G;
  col+=C2*.03*(1.-uv.y)*G;
`,
    // Sober: a few huge soft orbs of album colour drifting slowly, no edges or detail. Bass only warms the brightness.
    glow: `void main(){
  vec2 c=(gl_FragCoord.xy/R-.5)*vec2(R.x/R.y,1.);vec3 col=vec3(0.);
  for(int i=0;i<3;i++){float fi=float(i);
    vec2 o=vec2(sin(T*.045+fi*2.1)*.55,cos(T*.037+fi*1.7)*.32);
    float r=(.38+.08*sin(T*.03+fi*4.))*Q*(1.+B*.12);
    col+=mix(C2,C1,fi/2.)*exp(-dot(c-o,c-o)/(r*r))*(.22+E*.2+L*.12+B*.1);
  }
  col*=G;
`,
    // Water: light through a slowly heaving surface, a drifting net of caustics over deep colour. Like the smoke, the
    // surface is domain-warped by low noise; bass deepens the swell, mids stir the net, highs add a fine glitter.
    // Hits and tempo are ignored; only band levels (already smoothed) and loudness change it.
    water: `void main(){
  vec2 uv=gl_FragCoord.xy/R;vec2 c=(uv-.5)*vec2(R.x/R.y,1.);
  vec2 p=c*3.4/Q;float t=T*.22+23.;
  vec2 sw=vec2(vnoise(p*.55+vec2(t*.21,0.)),vnoise(p*.55+vec2(4.7,t*.17)))-.5;
  p+=sw*(.8+B*1.1);
  vec2 i=p,q=p-250.;float acc=1.;
  for(int n=0;n<4;n++){
    float tt=t*(1.-3.5/float(n+1));
    i=p+vec2(cos(tt-i.x)+sin(tt+i.y),sin(tt-i.y)+cos(tt+i.x))*(.85+M*.3);
    acc+=1./max(length(vec2(q.x/(sin(i.x+tt)/.005),q.y/(cos(i.y+tt)/.005))),.001);
  }
  acc=1.17-pow(acc*.2,1.4);
  float net=pow(clamp(acc,0.,1.1),12.);
  float glit=vnoise(p*7.+vec2(T*.5,-T*.35));
  net*=1.+H*1.4*smoothstep(.5,.9,glit);
  float depth=.5+.5*vnoise(p*.4+vec2(0.,t*.08));
  vec3 col=mix(C2,C1,smoothstep(.05,.7,net))*net*(.32+E*.35+L*.3+B*.12);
  col+=C2*(.04+.08*depth)*(.5+E*.5+B*.3);
  col*=smoothstep(1.2,.2,length(c*vec2(.8,1.)))*G;
`,
    // Stars drift slowly outward from the centre in layers, calm and contemplative. Everything is slow: loudness barely
    // quickens the drift, bass lets the stars swell and breathe, mids warm the colours, highs add a gentle shimmer.
    // Hits are ignored.
    stars: `void main(){
  vec2 c=(gl_FragCoord.xy/R-.5)*vec2(R.x/R.y,1.);vec3 col=vec3(0.);
  for(int i=0;i<5;i++){float fi=float(i);
    float z=fract(fi/5.+T*.03);
    vec2 p=c*mix(18.,2.5,z)/Q+fi*17.3;
    vec2 id=floor(p),f=fract(p)-.5;
    float rnd=hash(id+fi*13.);
    vec2 jit=(vec2(hash(id+3.1),hash(id+7.7))-.5)*.4;
    float size=(.035+.07*z)*(1.+B*.3);
    float star=smoothstep(size,0.,length(f-jit))*step(.62,rnd);
    float tw=.75+.25*sin(T*.5+rnd*60.)*(.5+H*.6);
    col+=mix(C2,C1,clamp(rnd+M*.25,0.,1.))*star*tw*smoothstep(0.,.25,z)*smoothstep(1.,.7,z)*(.4+E*.3+L*.1);
  }
  col*=G*1.1;col+=C2*exp(-dot(c,c)*3.)*.07*(.6+B*.6)*G;
`,
  };
  onMount(() => {
    const gl = canvas.getContext('webgl', { antialias: false, alpha: false, powerPreference: 'low-power' });
    if (!gl) return;
    const compile = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      return s;
    };
    const vs = compile(gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}');
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const prog = gl.createProgram()!;
    gl.attachShader(prog, vs);
    gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, HEAD + BODY[kind] + TAIL));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return;
    gl.useProgram(prog);
    const loc = gl.getAttribLocation(prog, 'a');
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    const u = (n: string) => gl.getUniformLocation(prog, n);
    const uR = u('R'),
      uT = u('T'),
      uC1 = u('C1'),
      uC2 = u('C2'),
      uB = u('B'),
      uM = u('M'),
      uH = u('H'),
      uE = u('E'),
      uL = u('L'),
      uK = u('K'),
      uG = u('G'),
      uQ = u('Q');
    // Stars are the calmest backdrop: bands are followed very slowly, so they change with passages, never with notes.
    const stars = kind === 'stars',
      up = stars ? 0.5 : 1.2,
      down = stars ? 0.25 : 0.5,
      kickUp = 3,
      kickDown = 1.2;
    const reduce = matchMedia('(prefers-reduced-motion:reduce)').matches;
    let w = 0,
      h = 0,
      raf = 0,
      last = 0,
      time = Math.random() * 200,
      flight = playing ? 1 : 0.35;
    const sm = { bass: 0, mid: 0, high: 0, loud: 0, lift: 0, kick: 0 };
    const lift = (c: number[], peak: number) => {
      const m = Math.max(c[0], c[1], c[2], 1) / 255;
      return c.map((v) => Math.min(1, (v / 255) * (peak / m)));
    };
    // Colours ease from one album to the next, but start on the current one.
    const c1 = lift(tint, 0.95),
      c2 = lift(tint2, 0.6);
    // Widest render size per backdrop, upscaled to fill: only the stars need crisp pixels; the glow is nothing but soft blobs.
    const cap = { stars: 960, aurora: 640, water: 640, glow: 320 }[kind];
    const fit = () => {
      const r = canvas.getBoundingClientRect(),
        s = Math.min(0.5, cap / Math.max(1, r.width));
      w = Math.max(2, Math.round(r.width * s));
      h = Math.max(2, Math.round(r.height * s));
      canvas.width = w;
      canvas.height = h;
      gl.viewport(0, 0, w, h);
    };
    const ro = new ResizeObserver(fit);
    ro.observe(canvas);
    fit();
    const draw = (now: number) => {
      raf = requestAnimationFrame(draw);
      const dt = now - last;
      if (dt < (playing ? 32 : 66)) return;
      const s = Math.min(0.1, dt / 1000);
      last = now;
      for (const key of ['bass', 'mid', 'high', 'loud', 'lift'] as const) {
        const g = Math.min(1, live[key] * reactivity);
        sm[key] += (g - sm[key]) * Math.min(1, s * (g > sm[key] ? up : down));
      }
      // Hits only add a soft, quickly fading lift to brightness.
      const kg = Math.min(1, live.kick * reactivity);
      sm.kick += (kg - sm.kick) * Math.min(1, s * (kg > sm.kick ? kickUp : kickDown));
      const pace = stars
        ? pace0 * (0.35 + sm.loud * 0.25 + sm.lift * 0.25)
        : pace0 * (0.6 + sm.loud * 0.5 + sm.lift * 0.5);
      flight += ((reduce ? 0 : playing ? pace : 0.3 * pace0) - flight) * Math.min(1, s * 1.5);
      time += s * flight;
      const a = lift(tint, 0.95),
        b = lift(tint2, 0.6),
        k = Math.min(1, s * 1.2);
      for (let i = 0; i < 3; i++) {
        c1[i] += (a[i] - c1[i]) * k;
        c2[i] += (b[i] - c2[i]) * k;
      }
      gl.uniform2f(uR, w, h);
      gl.uniform1f(uT, time % 5000);
      gl.uniform3f(uC1, c1[0], c1[1], c1[2]);
      gl.uniform3f(uC2, c2[0], c2[1], c2[2]);
      gl.uniform1f(uB, sm.bass);
      gl.uniform1f(uM, sm.mid);
      gl.uniform1f(uH, sm.high);
      gl.uniform1f(uE, sm.loud);
      gl.uniform1f(uL, sm.lift);
      gl.uniform1f(uK, sm.kick);
      gl.uniform1f(uG, intensity);
      gl.uniform1f(uQ, scale);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      onframe?.(now);
    };
    raf = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      gl.getExtension('WEBGL_lose_context')?.loseContext();
    };
  });
</script>

<canvas bind:this={canvas} class="fx" aria-hidden="true"></canvas>

<style>
  .fx {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    mix-blend-mode: screen;
    opacity: 0.9;
    pointer-events: none;
    animation: arrive 1.2s ease-out;
  }
  /* Mounts over a backdrop already on screen, so it fades in instead of popping. */
  @keyframes arrive {
    from {
      opacity: 0;
    }
  }
</style>
