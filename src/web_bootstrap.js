// Hi5Browser stages 7-10 JS surface: Canvas2D (op recording, host
// rasterises), Web Workers + WebSocket (host channel queue), media
// elements (host demux/metadata, MJPEG progressive frames), CSP
// eval gate. Bounded throughout; honest gaps are documented in
// docs/HI5BROWSER-BBC-FIX.md. This file is evaluated as part of the
// page bootstrap after the core DOM/fetch/timer shims; __h5bound and
// __h5added are populated after it, so element attach hooks are
// called from __h5decorate.
// ---- CSP eval gate (stage 10) ----
if(typeof __h5evalAllowed!=='undefined'&&!__h5evalAllowed){
  const blocked=function(){throw new DOMException("Refused to evaluate a string as JavaScript because 'unsafe-eval' is not an allowed source of script in the Content Security Policy",'EvalError')};
  globalThis.eval=blocked;
  const RealFunction=Function;
  globalThis.Function=function(){blocked()};
  globalThis.Function.prototype=RealFunction.prototype;
}
// ---- shared channel queue (workers, websockets, media) ----
const __h5channels=[];const __h5channelHandlers=new Map();let __h5channelId=0;
const __h5channelPush=e=>{if(__h5channels.length<64)__h5channels.push(e)};
const __h5channelNext=()=>__h5channels.length?JSON.stringify(__h5channels.shift()):'';
const __h5channelPending=()=>__h5channels.length>0;
const __h5channelEvent=(id,type,data,binary)=>{
  const h=__h5channelHandlers.get(id);if(!h)return;
  try{h(type,data,binary)}catch(_){}
};
const __h5cloneData=v=>{
  if(v===undefined)return'null';
  const s=JSON.stringify(v);
  if(s===undefined)throw new DOMException('Value could not be cloned','DataCloneError');
  if(s.length>65536)throw new DOMException('Message too large','DataCloneError');
  return s;
};
// ---- Blob URL registry (worker/blob sources) ----
const __h5blobs=new Map();
URL.createObjectURL=blob=>{
  const id='blob:'+(globalThis.location?location.origin:'null')+'/'+(++__h5channelId)+Math.floor(Math.random()*1e9);
  if(blob&&typeof blob._text==='string'&&__h5blobs.size<16)__h5blobs.set(id,blob._text);
  return id;
};
URL.revokeObjectURL=id=>{__h5blobs.delete(String(id))};
// ---- Canvas2D (stage 7) ----
globalThis.HTMLCanvasElement=class HTMLCanvasElement extends HTMLElement{};
globalThis.CanvasRenderingContext2D=class CanvasRenderingContext2D{};
globalThis.ImageData=class ImageData{
  constructor(a,b,c){if(typeof a==='number'){this.width=a;this.height=b;this.data=new Uint8ClampedArray(a*b*4);}
    else{this.data=a;this.width=b;this.height=c||(a.length/(4*b));}}
};
globalThis.Path2D=class Path2D{
  constructor(p){this.__sub=p?p.__sub.map(s=>s.slice()):[];this.__cur=null;}
  moveTo(x,y){this.__cur=[[x,y]];this.__sub.push(this.__cur);}
  lineTo(x,y){if(!this.__cur)this.moveTo(x,y);else this.__cur.push([x,y]);}
  closePath(){if(this.__cur&&this.__cur.length)this.__cur.push(this.__cur[0].slice());}
  rect(x,y,w,h){this.moveTo(x,y);this.lineTo(x+w,y);this.lineTo(x+w,y+h);this.lineTo(x,y+h);this.closePath();}
  arc(x,y,r,a0,a1,ccw){__h5arcInto(this,x,y,r,r,0,a0,a1,ccw);}
  ellipse(x,y,rx,ry,rot,a0,a1,ccw){__h5arcInto(this,x,y,rx,ry,rot,a0,a1,ccw);}
  quadraticCurveTo(cx,cy,x,y){const s=this.__cur&&this.__cur[this.__cur.length-1]||[cx,cy];
    for(let i=1;i<=16;i++){const t=i/16,u=1-t;this.lineTo(u*u*s[0]+2*u*t*cx+t*t*x,u*u*s[1]+2*u*t*cy+t*t*y);}}
  bezierCurveTo(c1x,c1y,c2x,c2y,x,y){const s=this.__cur&&this.__cur[this.__cur.length-1]||[c1x,c1y];
    for(let i=1;i<=24;i++){const t=i/24,u=1-t;this.lineTo(u*u*u*s[0]+3*u*u*t*c1x+3*u*t*t*c2x+t*t*t*x,u*u*u*s[1]+3*u*u*t*c1y+3*u*t*t*c2y+t*t*t*y);}}
};
function __h5arcInto(path,x,y,rx,ry,rot,a0,a1,ccw){
  let sweep=a1-a0;
  if(!ccw){while(sweep<0)sweep+=Math.PI*2;if(sweep>Math.PI*2)sweep=Math.PI*2;}
  else{while(sweep>0)sweep-=Math.PI*2;if(sweep<-Math.PI*2)sweep=-Math.PI*2;}
  const steps=Math.max(8,Math.min(72,Math.ceil(Math.abs(sweep)*Math.max(rx,ry)/4)));
  for(let i=0;i<=steps;i++){const a=a0+sweep*i/steps;
    const px=x+rx*Math.cos(a)*Math.cos(rot)-ry*Math.sin(a)*Math.sin(rot);
    const py=y+rx*Math.cos(a)*Math.sin(rot)+ry*Math.sin(a)*Math.cos(rot);
    if(i===0&&!path.__cur)path.moveTo(px,py);else path.lineTo(px,py);}
}
const __h5namedColors={black:[0,0,0],white:[255,255,255],red:[255,0,0],green:[0,128,0],blue:[0,0,255],
  yellow:[255,255,0],orange:[255,165,0],purple:[128,0,128],pink:[255,192,203],brown:[165,42,42],
  gray:[128,128,128],grey:[128,128,128],silver:[192,192,192],maroon:[128,0,0],olive:[128,128,0],
  lime:[0,255,0],aqua:[0,255,255],teal:[0,128,128],navy:[0,0,128],fuchsia:[255,0,255],
  cyan:[0,255,255],magenta:[255,0,255],gold:[255,215,0],coral:[255,127,80],salmon:[250,128,114],
  khaki:[240,230,140],beige:[245,245,220],ivory:[255,255,240],turquoise:[64,224,208],
  violet:[238,130,238],indigo:[75,0,130],crimson:[220,20,60],tomato:[255,99,71],
  steelblue:[70,130,180],seagreen:[46,139,87],skyblue:[135,206,235],royalblue:[65,105,225],
  darkblue:[0,0,139],darkgreen:[0,100,0],darkred:[139,0,0],darkgray:[169,169,169],
  lightblue:[173,216,230],lightgreen:[144,238,144],lightgray:[211,211,211],
  transparent:[0,0,0,0],rebeccapurple:[102,51,153]};
const __h5color=v=>{
  if(v&&typeof v==='object')return v; // gradient/pattern marker
  const s=String(v).trim().toLowerCase();
  if(__h5namedColors[s]){const c=__h5namedColors[s];return[c[0],c[1],c[2],c.length>3?c[3]:255];}
  let m=/^#([0-9a-f]{3,8})$/.exec(s);
  if(m){const h=m[1];
    if(h.length===3)return[parseInt(h[0]+h[0],16),parseInt(h[1]+h[1],16),parseInt(h[2]+h[2],16),255];
    if(h.length===4)return[parseInt(h[0]+h[0],16),parseInt(h[1]+h[1],16),parseInt(h[2]+h[2],16),parseInt(h[3]+h[3],16)];
    if(h.length===6)return[parseInt(h.slice(0,2),16),parseInt(h.slice(2,4),16),parseInt(h.slice(4,6),16),255];
    if(h.length===8)return[parseInt(h.slice(0,2),16),parseInt(h.slice(2,4),16),parseInt(h.slice(4,6),16),parseInt(h.slice(6,8),16)];
  }
  m=/^rgba?\(([^)]+)\)$/.exec(s);
  if(m){const p=m[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    const ch=i=>{const raw=m[1].split(/[\s,/]+/).filter(Boolean)[i];
      return raw&&raw.endsWith('%')?Math.round(parseFloat(raw)*2.55):Math.round(p[i]||0);};
    return[ch(0),ch(1),ch(2),p.length>3?Math.round(Math.max(0,Math.min(1,p[3]))*255):255];}
  m=/^hsla?\(([^)]+)\)$/.exec(s);
  if(m){const p=m[1].split(/[\s,/]+/).filter(Boolean);
    const h=((parseFloat(p[0])%360)+360)%360/360;
    const sat=parseFloat(p[1])/100,li=parseFloat(p[2])/100;
    const f=n=>{const k=(n+h*12)%12;const a=sat*Math.min(li,1-li);
      return Math.round(255*(li-a*Math.max(-1,Math.min(k-3,9-k,1))));};
    return[f(0),f(8),f(4),p.length>3?Math.round(parseFloat(p[3])*255):255];}
  return[0,0,0,255];
};
const __h5attachCanvas=n=>{
  if(n.__h5canvas)return n;n.__h5canvas=true;
  n.__ops=[];n.__dirty=false;
  let w=parseInt(n.getAttribute&&n.getAttribute('width'))||300;
  let h=parseInt(n.getAttribute&&n.getAttribute('height'))||150;
  Object.defineProperties(n,{
    width:{get(){return w},set(v){w=Math.max(0,Math.min(2048,parseInt(v)||0));n.__ops=[];n.__dirty=true;}},
    height:{get(){return h},set(v){h=Math.max(0,Math.min(2048,parseInt(v)||0));n.__ops=[];n.__dirty=true;}},
  });
  n.getContext=function(type){
    if(String(type)!=='2d')return null;
    if(n.__ctx)return n.__ctx;
    const ctx=Object.create(CanvasRenderingContext2D.prototype);
    let state={fill:[0,0,0,255],stroke:[0,0,0,255],alpha:1,lineWidth:1,font:'10px sans-serif',
      textAlign:'start',textBaseline:'alphabetic',m:[1,0,0,1,0,0],shadowColor:[0,0,0,0],
      shadowBlur:0,shadowOffsetX:0,shadowOffsetY:0,lineCap:'butt',lineJoin:'miter',dash:[]};
    const stack=[];let path=new Path2D();
    const push=op=>{if(n.__ops.length<2048){n.__ops.push(op);n.__dirty=true;}};
    const tx=(x,y)=>[state.m[0]*x+state.m[2]*y+state.m[4],state.m[1]*x+state.m[3]*y+state.m[5]];
    const styleOp=(style,x,y,w2,h2)=>{
      if(style&&style.__gradient)return['gr',x,y,w2,h2,style.x0,style.y0,style.x1,style.y1,style.stops,state.alpha];
      const c=Array.isArray(style)?style:[0,0,0,255];
      return['fr',x,y,w2,h2,c,state.alpha];
    };
    const shadowOp=op=>{
      if(state.shadowBlur>0||state.shadowOffsetX||state.shadowOffsetY){
        const sh=JSON.parse(JSON.stringify(op));
        const shift=(o,dx,dy)=>{if(o[0]==='fr'||o[0]==='sr'||o[0]==='gr'){o[1]+=dx;o[2]+=dy;}
          if(o[0]==='pa'){o[1]=o[1].map(sub=>sub.map(pt=>[pt[0]+dx,pt[1]+dy]));}
          if(o[0]==='tx'){o[1]+=dx;o[2]+=dy;}};
        shift(sh,state.shadowOffsetX,state.shadowOffsetY);
        if(sh[0]==='fr')sh[5]=state.shadowColor;
        if(sh[0]==='pa'){sh[2]=state.shadowColor;sh[3]=null;}
        if(sh[0]==='tx')sh[6]=state.shadowColor;
        push(sh);
      }
      push(op);
    };
    Object.defineProperties(ctx,{
      canvas:{value:n},
      fillStyle:{get(){return state.fill},set(v){state.fill=__h5color(v);}},
      strokeStyle:{get(){return state.stroke},set(v){state.stroke=__h5color(v);}},
      globalAlpha:{get(){return state.alpha},set(v){state.alpha=Math.max(0,Math.min(1,Number(v)||0));}},
      lineWidth:{get(){return state.lineWidth},set(v){state.lineWidth=Math.max(0.1,Number(v)||1);}},
      font:{get(){return state.font},set(v){state.font=String(v);}},
      textAlign:{get(){return state.textAlign},set(v){state.textAlign=String(v);}},
      textBaseline:{get(){return state.textBaseline},set(v){state.textBaseline=String(v);}},
      shadowColor:{get(){return state.shadowColor},set(v){state.shadowColor=__h5color(v);}},
      shadowBlur:{get(){return state.shadowBlur},set(v){state.shadowBlur=Math.max(0,Number(v)||0);}},
      shadowOffsetX:{get(){return state.shadowOffsetX},set(v){state.shadowOffsetX=Number(v)||0;}},
      shadowOffsetY:{get(){return state.shadowOffsetY},set(v){state.shadowOffsetY=Number(v)||0;}},
      lineCap:{get(){return state.lineCap},set(v){state.lineCap=String(v);}},
      lineJoin:{get(){return state.lineJoin},set(v){state.lineJoin=String(v);}},
      globalCompositeOperation:{get(){return'source-over'},set(){}},
      imageSmoothingEnabled:{get(){return true},set(){}},
    });
    ctx.save=()=>{stack.push(JSON.parse(JSON.stringify(state)));};
    ctx.restore=()=>{if(stack.length)state=stack.pop();};
    ctx.translate=(x,y)=>{state.m=[state.m[0],state.m[1],state.m[2],state.m[3],
      state.m[4]+state.m[0]*x+state.m[2]*y,state.m[5]+state.m[1]*x+state.m[3]*y];};
    ctx.scale=(x,y)=>{state.m=[state.m[0]*x,state.m[1]*x,state.m[2]*y,state.m[3]*y,state.m[4],state.m[5]];};
    ctx.rotate=a=>{const c=Math.cos(a),s=Math.sin(a);
      state.m=[state.m[0]*c+state.m[2]*s,state.m[1]*c+state.m[3]*s,
        -state.m[0]*s+state.m[2]*c,-state.m[1]*s+state.m[3]*c,state.m[4],state.m[5]];};
    ctx.transform=(a,b,c,d,e,f)=>{const m=state.m;
      state.m=[m[0]*a+m[2]*b,m[1]*a+m[3]*b,m[0]*c+m[2]*d,m[1]*c+m[3]*d,m[0]*e+m[2]*f+m[4],m[1]*e+m[3]*f+m[5]];};
    ctx.setTransform=(a,b,c,d,e,f)=>{state.m=[a,b,c,d,e,f];};
    ctx.resetTransform=()=>{state.m=[1,0,0,1,0,0];};
    ctx.getTransform=()=>({a:state.m[0],b:state.m[1],c:state.m[2],d:state.m[3],e:state.m[4],f:state.m[5]});
    const rectPath=(x,y,w2,h2)=>{const p=new Path2D();
      const pts=[[x,y],[x+w2,y],[x+w2,y+h2],[x,y+h2]].map(([px,py])=>tx(px,py));
      p.moveTo(pts[0][0],pts[0][1]);for(let i=1;i<4;i++)p.lineTo(pts[i][0],pts[i][1]);p.closePath();return p;};
    const isAxisAligned=()=>state.m[1]===0&&state.m[2]===0;
    ctx.fillRect=(x,y,w2,h2)=>{
      if(isAxisAligned()){const[px,py]=tx(x,y);
        shadowOp(styleOp(state.fill,px,py,w2*state.m[0],h2*state.m[3]));}
      else{const p=rectPath(x,y,w2,h2);
        shadowOp(['pa',p.__sub,Array.isArray(state.fill)?state.fill:[0,0,0,255],null,state.alpha,state.lineWidth,false]);}};
    ctx.clearRect=(x,y,w2,h2)=>{const[px,py]=tx(x,y);push(['cl',px,py,w2*state.m[0],h2*state.m[3]]);};
    ctx.strokeRect=(x,y,w2,h2)=>{
      if(isAxisAligned()){const[px,py]=tx(x,y);
        push(['sr',px,py,w2*state.m[0],h2*state.m[3],Array.isArray(state.stroke)?state.stroke:[0,0,0,255],state.alpha,state.lineWidth]);}
      else{const p=rectPath(x,y,w2,h2);
        push(['pa',p.__sub,null,Array.isArray(state.stroke)?state.stroke:[0,0,0,255],state.alpha,state.lineWidth,false]);}};
    ctx.beginPath=()=>{path=new Path2D();};
    ctx.moveTo=(x,y)=>{const[px,py]=tx(x,y);path.moveTo(px,py);};
    ctx.lineTo=(x,y)=>{const[px,py]=tx(x,y);path.lineTo(px,py);};
    ctx.closePath=()=>path.closePath();
    ctx.rect=(x,y,w2,h2)=>{const p=rectPath(x,y,w2,h2);path.__sub.push(...p.__sub);path.__cur=null;};
    ctx.roundRect=(x,y,w2,h2)=>ctx.rect(x,y,w2,h2);
    ctx.arc=(x,y,r,a0,a1,ccw)=>{const p=new Path2D();__h5arcInto(p,x,y,r,r,0,a0,a1,ccw);
      for(const sub of p.__sub){const mapped=sub.map(([px,py])=>tx(px,py));
        path.__sub.push(mapped);}path.__cur=path.__sub[path.__sub.length-1]||null;};
    ctx.ellipse=(x,y,rx,ry,rot,a0,a1,ccw)=>{const p=new Path2D();__h5arcInto(p,x,y,rx,ry,rot,a0,a1,ccw);
      for(const sub of p.__sub)path.__sub.push(sub.map(([px,py])=>tx(px,py)));
      path.__cur=path.__sub[path.__sub.length-1]||null;};
    ctx.quadraticCurveTo=(cx,cy,x,y)=>{const s=path.__cur&&path.__cur[path.__cur.length-1];
      if(!s){ctx.moveTo(cx,cy);return;}
      const[cpx,cpy]=tx(cx,cy),[px,py]=tx(x,y);
      for(let i=1;i<=16;i++){const t=i/16,u=1-t;
        path.lineTo(u*u*s[0]+2*u*t*cpx+t*t*px,u*u*s[1]+2*u*t*cpy+t*t*py);}};
    ctx.bezierCurveTo=(c1x,c1y,c2x,c2y,x,y)=>{const s=path.__cur&&path.__cur[path.__cur.length-1];
      if(!s){ctx.moveTo(c1x,c1y);return;}
      const[a1x,a1y]=tx(c1x,c1y),[a2x,a2y]=tx(c2x,c2y),[px,py]=tx(x,y);
      for(let i=1;i<=24;i++){const t=i/24,u=1-t;
        path.lineTo(u*u*u*s[0]+3*u*u*t*a1x+3*u*t*t*a2x+t*t*t*px,
          u*u*u*s[1]+3*u*u*t*a1y+3*u*t*t*a2y+t*t*t*py);}};
    const pathOf=a=>a instanceof Path2D?a:path;
    ctx.fill=(a,b)=>{const p=pathOf(a);const rule=typeof a==='string'?a:b;
      if(p.__sub.length)shadowOp(['pa',p.__sub.map(s=>s.slice()),
        Array.isArray(state.fill)?state.fill:[0,0,0,255],null,state.alpha,state.lineWidth,rule==='evenodd']);};
    ctx.stroke=a=>{const p=pathOf(a);
      if(p.__sub.length)push(['pa',p.__sub.map(s=>s.slice()),null,
        Array.isArray(state.stroke)?state.stroke:[0,0,0,255],state.alpha,state.lineWidth,false,state.dash]);};
    ctx.clip=()=>{};
    ctx.isPointInPath=()=>false;
    const fontPx=()=>{const m=/(\d+(?:\.\d+)?)px/.exec(state.font);return m?parseFloat(m[1]):10;};
    ctx.measureText=t=>({width:String(t).length*fontPx()*0.55,
      actualBoundingBoxAscent:fontPx()*0.8,actualBoundingBoxDescent:fontPx()*0.2});
    const textOp=(t,x,y,style)=>{
      const[px,py]=tx(x,y);const size=fontPx();
      const bold=/\b(bold|[6-9]00)\b/.test(state.font)?1:0;
      let align=0;if(state.textAlign==='center')align=1;
      else if(state.textAlign==='right'||state.textAlign==='end')align=2;
      let baseline=py;
      if(state.textBaseline==='top')baseline=py+size;
      else if(state.textBaseline==='middle')baseline=py+size*0.35;
      else if(state.textBaseline==='bottom')baseline=py-size*0.2;
      shadowOp(['tx',px,baseline,size,align,bold,
        Array.isArray(style)?style:[0,0,0,255],state.alpha,String(t).slice(0,256)]);
    };
    ctx.fillText=(t,x,y)=>textOp(t,x,y,state.fill);
    ctx.strokeText=(t,x,y)=>textOp(t,x,y,state.stroke);
    ctx.createLinearGradient=(x0,y0,x1,y1)=>{const[a,b]=tx(x0,y0),[c,d]=tx(x1,y1);
      const g={__gradient:true,x0:a,y0:b,x1:c,y1:d,stops:[],
        addColorStop(off,color){this.stops.push([Math.max(0,Math.min(1,Number(off)||0)),__h5color(color)]);}};
      return g;};
    ctx.createRadialGradient=(x0,y0,r0,x1,y1,r1)=>ctx.createLinearGradient(x0-r0,y0,x1+r1,y1);
    ctx.createConicGradient=(a,x,y)=>ctx.createLinearGradient(x-50,y,x+50,y);
    ctx.createPattern=()=>[128,128,128,255];
    ctx.drawImage=(img,...args)=>{
      // Only canvas sources have pixels we can replay (op splice
      // with translate/scale). Image/video sources are a documented
      // gap: no decoded-pixel readback path exists yet.
      if(!img||!img.__ops)return;
      let sx=0,sy=0,sw=img.width,sh=img.height,dx,dy,dw,dh;
      if(args.length===2){[dx,dy]=args;dw=sw;dh=sh;}
      else if(args.length===4){[dx,dy,dw,dh]=args;}
      else if(args.length===8){[sx,sy,sw,sh,dx,dy,dw,dh]=args;}
      else return;
      const kx=dw/Math.max(1,sw),ky=dh/Math.max(1,sh);
      const mapPt=([px,py])=>tx(dx+(px-sx)*kx,dy+(py-sy)*ky);
      for(const op of img.__ops){
        const o=JSON.parse(JSON.stringify(op));
        if(o[0]==='fr'||o[0]==='sr'||o[0]==='cl'||o[0]==='gr'){
          const[px,py]=mapPt([o[1],o[2]]);o[1]=px;o[2]=py;o[3]*=kx;o[4]*=ky;
          if(o[0]==='gr'){const[a,b]=mapPt([o[5],o[6]]),[c,d]=mapPt([o[7],o[8]]);
            o[5]=a;o[6]=b;o[7]=c;o[8]=d;}
        }else if(o[0]==='pa'){o[1]=o[1].map(sub=>sub.map(mapPt));}
        else if(o[0]==='tx'){const[px,py]=mapPt([o[1],o[2]]);o[1]=px;o[2]=py;o[3]*=ky;}
        else continue;
        push(o);
      }
    };
    ctx.getImageData=(x,y,w2,h2)=>new ImageData(Math.max(1,w2|0),Math.max(1,h2|0));
    ctx.createImageData=(a,b)=>a instanceof ImageData?new ImageData(a.width,a.height):new ImageData(a,b);
    ctx.putImageData=(img,dx,dy)=>{
      if(!img||!img.data)return;
      const w2=Math.min(img.width,256),h2=Math.min(img.height,256);
      for(let row=0;row<h2;row++){
        let runStart=0,runColor=null;
        const flush=end=>{if(runColor&&runColor[3]>0)
          push(['fr',dx+runStart,dy+row,end-runStart,1,runColor,1]);};
        for(let col=0;col<w2;col++){
          const i=(row*img.width+col)*4;
          const c=[img.data[i],img.data[i+1],img.data[i+2],img.data[i+3]];
          if(!runColor||c.some((v,k)=>v!==runColor[k])){flush(col);runStart=col;runColor=c;}
        }
        flush(w2);
      }
    };
    ctx.setLineDash=d=>{state.dash=Array.isArray(d)?d.slice(0,8).map(Number):[];};
    ctx.getLineDash=()=>state.dash.slice();
    n.__ctx=ctx;return ctx;
  };
  n.toDataURL=()=>'data:,';
  n.toBlob=cb=>{if(typeof cb==='function')Promise.resolve().then(()=>cb(new Blob([],{type:'image/png'})));};
  n.captureStream=()=>{throw new DOMException('captureStream unsupported','NotSupportedError')};
  return n;
};
const __h5canvasSnapshot=()=>{
  const out=[];
  const collect=(list,base)=>{
    list.forEach((n,i)=>{
      if(n&&n.__h5canvas&&n.__dirty&&n.__ops.length){
        out.push({i:base+i,w:n.width,h:n.height,ops:n.__ops});
        n.__dirty=false;
      }
    });
  };
  collect(__h5bound,0);collect(__h5added,1000);
  return out.length?JSON.stringify(out):'';
};
// ---- Web Workers (stage 8) ----
globalThis.Worker=class Worker{
  constructor(url,opts){
    this.__id=++__h5channelId;this.onmessage=null;this.onerror=null;
    this.__listeners={message:[],error:[]};this.__terminated=false;
    const target=String(url);
    const id=this.__id;
    __h5channelHandlers.set(id,(type,data)=>{
      if(this.__terminated)return;
      if(type==='worker-message'){
        let value;try{value=JSON.parse(data)}catch(_){value=data}
        const e={type:'message',data:value,target:this,currentTarget:this};
        if(typeof this.onmessage==='function')this.onmessage(e);
        for(const f of this.__listeners.message.slice())f(e);
      }else if(type==='worker-error'){
        const e={type:'error',message:String(data||'Worker error'),target:this};
        if(typeof this.onerror==='function')this.onerror(e);
        for(const f of this.__listeners.error.slice())f(e);
      }
    });
    const blobSource=__h5blobs.get(target);
    __h5channelPush({id,kind:'worker-start',url:target,
      source:blobSource!==undefined?blobSource:null,
      name:opts&&opts.name?String(opts.name):''});
  }
  postMessage(data){
    if(this.__terminated)return;
    __h5channelPush({id:this.__id,kind:'worker-msg',data:__h5cloneData(data)});
  }
  terminate(){
    if(this.__terminated)return;this.__terminated=true;
    __h5channelPush({id:this.__id,kind:'worker-terminate'});
    __h5channelHandlers.delete(this.__id);
  }
  addEventListener(t,f){const a=this.__listeners[t];if(a&&typeof f==='function'&&a.length<8)a.push(f);}
  removeEventListener(t,f){const a=this.__listeners[t];
    if(a)this.__listeners[t]=a.filter(h=>h!==f);}
};
globalThis.SharedWorker=class SharedWorker{
  constructor(){throw new DOMException('SharedWorker unsupported','NotSupportedError')}
};
// ---- WebSocket (stage 8) ----
globalThis.WebSocket=class WebSocket{
  constructor(url,protocols){
    const target=String(url);
    if(!/^wss?:\/\//i.test(target))throw new DOMException('Invalid WebSocket URL','SyntaxError');
    this.__id=++__h5channelId;this.url=target;
    this.readyState=0;this.protocol='';this.extensions='';
    this.binaryType='blob';this.bufferedAmount=0;
    this.onopen=null;this.onmessage=null;this.onerror=null;this.onclose=null;
    this.__listeners={open:[],message:[],error:[],close:[]};
    const id=this.__id;
    __h5channelHandlers.set(id,(type,data,binary)=>{
      if(type==='ws-open'){
        this.readyState=1;this.protocol=String(data||'');
        this.__fire('open',{type:'open',target:this});
      }else if(type==='ws-message'){
        let value=data;
        if(binary){
          const bytes=Uint8Array.from(atob(data),c=>c.charCodeAt(0));
          value=this.binaryType==='arraybuffer'?bytes.buffer:new Blob([bytes]);
        }
        this.__fire('message',{type:'message',data:value,target:this,origin:''});
      }else if(type==='ws-error'){
        this.__fire('error',{type:'error',target:this});
      }else if(type==='ws-close'){
        let code=1006,reason='';
        try{const parsed=JSON.parse(data);code=parsed.code;reason=parsed.reason||'';}catch(_){}
        this.readyState=3;
        this.__fire('close',{type:'close',code,reason,wasClean:code===1000,target:this});
        __h5channelHandlers.delete(id);
      }
    });
    const protos=protocols===undefined?[]:
      (Array.isArray(protocols)?protocols.map(String):[String(protocols)]);
    __h5channelPush({id,kind:'ws-connect',url:target,protocols:protos.slice(0,8)});
  }
  __fire(t,e){
    const handler=this['on'+t];
    if(typeof handler==='function')handler.call(this,e);
    for(const f of this.__listeners[t].slice())f.call(this,e);
  }
  send(data){
    if(this.readyState===0)throw new DOMException('WebSocket is still CONNECTING','InvalidStateError');
    if(this.readyState!==1)return;
    if(typeof data==='string'){
      if(data.length>65536)throw new DOMException('Message too large','DataCloneError');
      __h5channelPush({id:this.__id,kind:'ws-send',data,binary:false});
    }else{
      let bytes;
      if(data instanceof ArrayBuffer)bytes=new Uint8Array(data);
      else if(ArrayBuffer.isView(data))bytes=new Uint8Array(data.buffer,data.byteOffset,data.byteLength);
      else if(data&&typeof data._text==='string')bytes=new TextEncoder().encode(data._text);
      else throw new TypeError('Unsupported WebSocket data');
      if(bytes.length>65536)throw new DOMException('Message too large','DataCloneError');
      let bin='';for(let i=0;i<bytes.length;i+=8192)
        bin+=String.fromCharCode.apply(null,bytes.subarray(i,i+8192));
      __h5channelPush({id:this.__id,kind:'ws-send',data:btoa(bin),binary:true});
    }
  }
  close(code,reason){
    if(this.readyState===3)return;
    this.readyState=2;
    __h5channelPush({id:this.__id,kind:'ws-close',
      code:code===undefined?1000:Number(code),reason:String(reason||'').slice(0,123)});
  }
  addEventListener(t,f){const a=this.__listeners[t];
    if(a&&typeof f==='function'&&a.length<8)a.push(f);}
  removeEventListener(t,f){const a=this.__listeners[t];
    if(a)this.__listeners[t]=a.filter(h=>h!==f);}
};
WebSocket.CONNECTING=0;WebSocket.OPEN=1;WebSocket.CLOSING=2;WebSocket.CLOSED=3;
// ---- Media elements (stage 9) ----
globalThis.HTMLMediaElement=class HTMLMediaElement extends HTMLElement{};
globalThis.HTMLVideoElement=class HTMLVideoElement extends HTMLMediaElement{};
globalThis.HTMLAudioElement=class HTMLAudioElement extends HTMLMediaElement{};
globalThis.MediaSource=class MediaSource{
  constructor(){this.readyState='closed';this.sourceBuffers=[];this.activeSourceBuffers=[];}
  addSourceBuffer(){throw new DOMException('MSE SourceBuffer unsupported: no H.264/AAC/VP9 decoder','NotSupportedError')}
  endOfStream(){}
  static isTypeSupported(){return false;}
};
const __h5canPlay=type=>{
  const mime=String(type||'').toLowerCase();
  const semi=mime.indexOf(';');
  const base=(semi>=0?mime.slice(0,semi):mime).trim();
  const params=semi>=0?mime.slice(semi+1):'';
  const m=/codecs\s*=\s*"?([^";]+)"?/.exec(params);
  const codecs=m?m[1].split(',').map(s=>s.trim()):[];
  if(base==='video/mp4'||base==='video/quicktime'){
    if(!codecs.length)return'maybe';
    return codecs.every(c=>['jpeg','mjpa','mjpb','png'].includes(c))?'probably':'';
  }
  return'';
};
const __h5attachMedia=n=>{
  if(n.__h5media)return n;n.__h5media=true;
  const isVideo=n.tagName==='VIDEO';
  n.__media={duration:NaN,videoWidth:0,videoHeight:0,readyState:0,networkState:0,
    paused:true,ended:false,currentTime:0,seeking:false,error:null,renderable:false};
  const boundIndex=()=>n.__h5boundIndex===undefined?-1:n.__h5boundIndex;
  const queueLoad=()=>{
    const src=n.getAttribute('src')||'';
    if(!src)return;
    n.__media.networkState=2;
    __h5channelPush({id:0,kind:'media-load',bound:boundIndex(),url:src});
  };
  Object.defineProperties(n,{
    src:{get(){return n.getAttribute('src')||''},
      set(v){n.setAttribute('src',String(v));queueLoad();}},
    currentSrc:{get(){return n.getAttribute('src')||''}},
    duration:{get(){return n.__media.duration}},
    videoWidth:{get(){return n.__media.videoWidth}},
    videoHeight:{get(){return n.__media.videoHeight}},
    readyState:{get(){return n.__media.readyState}},
    networkState:{get(){return n.__media.networkState}},
    paused:{get(){return n.__media.paused}},
    ended:{get(){return n.__media.ended}},
    seeking:{get(){return n.__media.seeking}},
    error:{get(){return n.__media.error}},
    currentTime:{get(){return n.__media.currentTime},
      set(v){const t=Math.max(0,Number(v)||0);n.__media.currentTime=t;
        __h5channelPush({id:0,kind:'media-seek',bound:boundIndex(),time:t});}},
    playbackRate:{value:1,writable:true},
    defaultPlaybackRate:{value:1,writable:true},
    volume:{value:1,writable:true},
    muted:{get(){return n.hasAttribute('muted')},set(v){if(v)n.setAttribute('muted','');else n.removeAttribute('muted');}},
    loop:{get(){return n.hasAttribute('loop')},set(v){if(v)n.setAttribute('loop','');else n.removeAttribute('loop');}},
    autoplay:{get(){return n.hasAttribute('autoplay')},set(v){if(v)n.setAttribute('autoplay','');else n.removeAttribute('autoplay');}},
    controls:{get(){return n.hasAttribute('controls')},set(v){if(v)n.setAttribute('controls','');else n.removeAttribute('controls');}},
    preload:{get(){return n.getAttribute('preload')||''},set(v){n.setAttribute('preload',String(v));}},
    poster:{get(){return n.getAttribute('poster')||''},set(v){n.setAttribute('poster',String(v));}},
    buffered:{get(){const d=n.__media.duration;
      return{length:isFinite(d)?1:0,start:()=>0,end:()=>isFinite(d)?d:0};}},
    seekable:{get(){const d=n.__media.duration;
      return{length:isFinite(d)?1:0,start:()=>0,end:()=>isFinite(d)?d:0};}},
    played:{get(){return{length:0,start:()=>0,end:()=>0};}},
  });
  n.canPlayType=__h5canPlay;
  n.load=()=>{n.__media.readyState=0;n.__media.duration=NaN;queueLoad();};
  n.play=()=>{
    __h5channelPush({id:0,kind:'media-play',bound:boundIndex()});
    if(n.__media.renderable){n.__media.paused=false;n.__media.ended=false;
      return Promise.resolve();}
    // Host decides after demux; reject honestly when no decoder.
    return new Promise((resolve,reject)=>{
      n.__playWait={resolve,reject};
      setTimeout(()=>{if(n.__playWait){n.__playWait=null;
        reject(new DOMException('No supported media decoder for this resource','NotSupportedError'));}},4000);
    });
  };
  n.pause=()=>{n.__media.paused=true;
    __h5channelPush({id:0,kind:'media-pause',bound:boundIndex()});};
  n.__mediaEvent=(type,detail)=>{
    const m=n.__media;
    if(type==='loadedmetadata'&&detail){
      m.duration=detail.duration;m.videoWidth=detail.width||0;
      m.videoHeight=detail.height||0;m.readyState=1;m.networkState=1;
      m.renderable=!!detail.renderable;
    }
    if(type==='canplay'){m.readyState=3;}
    if(type==='playing'){m.paused=false;m.ended=false;
      if(n.__playWait){n.__playWait.resolve();n.__playWait=null;}}
    if(type==='pause'){m.paused=true;}
    if(type==='ended'){m.paused=true;m.ended=true;}
    if(type==='timeupdate'&&detail)m.currentTime=detail.time;
    if(type==='error'){
      m.error={code:4,message:String(detail||'Media error')};m.networkState=3;
      if(n.__playWait){n.__playWait.reject(
        new DOMException(m.error.message,'NotSupportedError'));n.__playWait=null;}
    }
    const e={type,target:n,currentTarget:n};
    const handler=n['on'+type];
    if(typeof handler==='function')try{handler.call(n,e)}catch(_){}
    for(const f of((n.__listeners||{})[type]||[]).slice())try{f.call(n,e)}catch(_){}
  };
  // Autoplay/preload fetch is host-driven from the parsed media
  // table; JS-created elements load on src set / load() / play().
  return n;
};
const __h5mediaEvent=(bound,type,detail)=>{
  const n=__h5bound[bound];
  if(n&&n.__mediaEvent)n.__mediaEvent(type,detail);
};
