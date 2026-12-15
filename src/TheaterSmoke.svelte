<script lang="ts">
  import { onMount } from 'svelte';
  // Theater's idle backdrop: slow domain-warped smoke on the GPU, tinted by the album palette.
  // `live` is a shared object the spectrum updates (bass/mid/high/loud, 0..1); read every frame, no re-render.
  // Rendered at reduced resolution (640 px wide at most) and capped to 30 fps: it is soft by nature and sits on a second monitor.
  // Each band has its own job: bass is the body (thickness, slow breathing, rising drift), mids twist it,
  // highs add fine shimmer and crisp edges. mood (per track) sets the baseline: calm is large, slow and soft,
  // energetic is smaller, faster and sharper. tension draws the smoke in, a drop (burst) blows it out,
  // Everything glides: hits are ignored, a drop is a slow bloom, never a push. beat paces the breathing (one swell per bar).
  let {
    live,
    palette = [],
    playing,
    speed: pace0 = 1,
    intensity = 1,
    reactivity = 1,
    scale = 1,
    onframe,
  }: {
    live: {
      bass: number;
      mid: number;
      high: number;
      loud: number;
      kick: number;
      lift: number;
      mood: number;
      tension: number;
      burst: number;
      beat: number;
    };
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
  const FRAG = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform vec2 R;uniform float T,Y,Z;uniform vec3 C1,C2;uniform float B,M,H,E,L,D,N,X,W,G,Q;
float hash(vec2 p){vec3 p3=fract(vec3(p.xyx)*.1031);p3+=dot(p3,p3.yzx+33.33);return fract((p3.x+p3.y)*p3.z);}
vec2 hash22(vec2 p){vec3 p3=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973));p3+=dot(p3,p3.yzx+33.33);return -1.+2.*fract((p3.xx+p3.yz)*p3.zy);}
// Gradient noise with a quintic fade: no grid creases, so the smoke stays seamless.
float noise(vec2 p){vec2 i=floor(p),f=fract(p);vec2 u=f*f*f*(f*(f*6.-15.)+10.);
  return mix(mix(dot(hash22(i),f),dot(hash22(i+vec2(1,0)),f-vec2(1,0)),u.x),mix(dot(hash22(i+vec2(0,1)),f-vec2(0,1)),dot(hash22(i+vec2(1,1)),f-vec2(1,1)),u.x),u.y);}
// g: how much each finer octave keeps. Highs raise it, so busy tops show up as fine detail.
// o: octaves. The first warp layer only bends the others; its 5th octave (1/32) is invisible, so it uses 4.
float fbm(vec2 p,float g,int o){float v=0.,a=.5;mat2 m=mat2(.8,.6,-.6,.8)*2.03;for(int i=0;i<5;i++){if(i>=o)break;v+=a*noise(p);p=m*p+vec2(17.3,9.1);a*=g;}return clamp(v*1.05+.5,0.,1.);}
void main(){
  vec2 uv=gl_FragCoord.xy/R;vec2 c=(uv-.5)*vec2(R.x/R.y,1.);
  // Build-ups slowly draw the smoke in toward the cover; after a drop it slowly blooms back out.
  // Calm tracks get large, slow structures; energetic ones smaller, busier ones.
  vec2 cs=c*Q*(1.+N*.1-X*.07);
  vec2 p=cs*mix(1.7,2.7,D)+vec2(0.,-Y);float t=T*.04;
  float g=.45+H*.05+D*.03;
  vec2 q=vec2(fbm(p+t,.5,4),fbm(p+vec2(5.2,1.3)-t,.5,4));
  // Mids (and tension) twist the smoke harder.
  float warp=.9+M*1.1+D*.5+N*.3;
  vec2 r=vec2(fbm(p+warp*q+vec2(1.7,9.2)+t*1.5,g,5),fbm(p+warp*q+vec2(8.3,2.8)-t,g,5));
  float f=fbm(p+2.*r,g,5);
  // Highs: a slow fine shimmer inside the wisps (own clock, so it never jumps).
  f+=noise(p*3.+r*2.+Z)*.02*H;
  // Edges: soft and diffuse when calm, crisp with highs, tension and energy.
  float sharp=clamp(H*.25+N*.25+D*.2,0.,1.),w=mix(.32,.13,sharp);
  float d=smoothstep(.55-w,.55+w,f)*(.5+.5*length(q));
  // Bass is the body: thicker smoke, breathing slowly with the bar.
  d*=.55+B*.55+W*(.08+B*.14);
  // Tone balance: bass-heavy leans to the darker palette colour, bright tops to the main one.
  float bal=clamp(H-B,-1.,1.)*.15;
  vec3 col=mix(C2,C1,smoothstep(.3-M*.12-bal,.9-M*.12-bal,f+r.x*.3))*d*(.13+D*.12+M*.14+B*.1+L*.16);
  col+=C1*pow(f,4.)*H*.22;
  // Lit from behind the cover: wider in intense sections and on a drop, narrower in a build-up.
  col+=C1*exp(-dot(c,c)*max(.8,3.2-L*1.2+N*1.6-X*.8))*(.03+B*.07+L*.04+X*.06)*(.4+f);
  col*=smoothstep(1.15+L*.2-N*.1+X*.12,.25,length(c*vec2(.85,1.)));
  // Slight contrast curve: quiet parts can fall nearly dark, peaks stand out.
  col=pow(max(col,0.),vec3(1.12))*(.7+E*.3+L*.35+X*.12)*G;
  col+=(hash(gl_FragCoord.xy)-.5)*.012;
  gl_FragColor=vec4(max(col,0.),1.);
}`;
  onMount(() => {
    const gl = canvas.getContext('webgl', { antialias: false, alpha: false, powerPreference: 'low-power' });
    if (!gl) return;
    const compile = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      return s;
    };
    const prog = gl.createProgram()!;
    gl.attachShader(prog, compile(gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}'));
    gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, FRAG));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return;
    gl.useProgram(prog);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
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
      uY = u('Y'),
      uZ = u('Z'),
      uD = u('D'),
      uN = u('N'),
      uX = u('X'),
      uW = u('W'),
      uG = u('G'),
      uQ = u('Q');
    const reduce = matchMedia('(prefers-reduced-motion:reduce)').matches;
    let w = 0,
      h = 0,
      raf = 0,
      last = 0,
      time = Math.random() * 200,
      rise = 0,
      shimmer = 0,
      bar = 0,
      speed = playing ? 1 : 0.35;
    const sm = { bass: 0, mid: 0, high: 0, loud: 0, lift: 0, mood: 0.35, tension: 0, burst: 0 };
    // Keep hue, lift dark palettes so the smoke is visible; C2 stays the darker partner.
    const lift = (c: number[], peak: number) => {
      const m = Math.max(c[0], c[1], c[2], 1) / 255;
      return c.map((v) => Math.min(1, (v / 255) * (peak / m)));
    };
    // Colours ease from one album to the next, but start on the current one.
    const c1 = lift(tint, 0.95),
      c2 = lift(tint2, 0.6);
    // Smoke is the heaviest shader and soft by nature: at most 640 px wide, upscaled.
    const fit = () => {
      const r = canvas.getBoundingClientRect(),
        s = Math.min(0.5, 640 / Math.max(1, r.width));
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
      // Second smoothing stage. Band levels shape the smoke but follow slowly, so it changes with passages, not notes; loudness, section,
      // mood and tension drive overall brightness and pace, so they glide.
      for (const key of ['bass', 'mid', 'high'] as const) {
        const g = Math.min(1, live[key] * reactivity);
        sm[key] += (g - sm[key]) * Math.min(1, s * (g > sm[key] ? 0.9 : 0.4));
      }
      // A drop arrives as a step; easing it in over ~2 s turns it into a slow bloom.
      sm.burst += (live.burst - sm.burst) * Math.min(1, s * (live.burst > sm.burst ? 0.6 : 0.4));
      for (const key of ['loud', 'lift', 'mood', 'tension'] as const) {
        const g = live[key];
        sm[key] += (g - sm[key]) * Math.min(1, s * (g > sm[key] ? 1.6 : 0.7));
      }
      // Clocks are integrated, never set, so changes in pace never make the smoke jump.
      // Calm tracks drift slowly; energetic ones, loud sections and build-ups move faster.
      const pace = pace0 * (0.55 + sm.mood * 0.9 + sm.loud * 0.4 + sm.lift * 0.7 + sm.tension * 0.4);
      speed += ((reduce ? 0 : playing ? pace : 0.3) - speed) * Math.min(1, s * 1.5);
      time += s * speed;
      // Bass pushes the smoke upward; highs run the fine shimmer.
      if (!reduce) {
        rise += s * speed * (0.012 + sm.bass * 0.05);
        shimmer += s * speed * (0.04 + sm.high * 0.15);
        // One slow swell per bar (4 beats) at the estimated tempo, else every ~8 s.
        if (playing) bar += s * (live.beat > 0 ? live.beat / 240 : 0.125);
      }
      const breath = reduce ? 0.5 : 0.5 - 0.5 * Math.cos(bar * Math.PI * 2);
      const a = lift(tint, 0.95),
        b = lift(tint2, 0.6),
        k = Math.min(1, s * 1.2);
      for (let i = 0; i < 3; i++) {
        c1[i] += (a[i] - c1[i]) * k;
        c2[i] += (b[i] - c2[i]) * k;
      }
      gl.uniform2f(uR, w, h);
      gl.uniform1f(uT, time);
      gl.uniform3f(uC1, c1[0], c1[1], c1[2]);
      gl.uniform3f(uC2, c2[0], c2[1], c2[2]);
      gl.uniform1f(uB, sm.bass);
      gl.uniform1f(uM, sm.mid);
      gl.uniform1f(uH, sm.high);
      gl.uniform1f(uE, sm.loud);
      gl.uniform1f(uL, sm.lift);
      gl.uniform1f(uY, rise % 1000);
      gl.uniform1f(uZ, shimmer % 1000);
      gl.uniform1f(uD, sm.mood);
      gl.uniform1f(uN, sm.tension);
      gl.uniform1f(uX, sm.burst);
      gl.uniform1f(uW, breath);
      gl.uniform1f(uG, intensity);
      gl.uniform1f(uQ, 1 / scale);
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

<canvas bind:this={canvas} class="smoke" aria-hidden="true"></canvas>

<style>
  .smoke {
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
