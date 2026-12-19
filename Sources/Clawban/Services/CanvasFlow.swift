import Foundation

/// The interactive flow diagram behind `clawban.diagram(el, spec)` (and every `flow` block of `clawban_sketch`).
///
/// Spec: `{nodes:[{id, label, sub?, detail?, status?, group?}], edges:[[from,to,label?] | {from,to,label?,dashed?,live?}],
/// direction?: 'LR'|'TB', height?, legend?: {done:'live already', …}, steps?: [{from,to,say,payload?} | {node,say,payload?}]}`.
///
/// What a reader gets, React-Flow style: nodes drawn at a readable size (never shrunk to fit the page), drag the
/// background to pan, ⌘/ctrl-scroll or pinch to zoom, drag a node to move it, click a node to see its detail and what
/// feeds it and what it feeds (the rest dims), a minimap for big graphs, an expand button, and, with `steps`, a
/// walkthrough whose camera flies to each hop while a packet travels the arrow. Live edges flow; running nodes pulse.
/// The script is fixed text: spec data only ever reaches the page through `textContent` / escaped markup.
enum CanvasFlow {
    /// Dropped into the `clawban` runtime's closure, where `cb`, `el`, `esc` and `empty` already exist.
    static let script = #"""
    var SC={done:'#4DCC85',running:'#5C85FF',review:'#B37AFA',todo:'var(--faint)',blocked:'#F56161',warn:'#FAB838'};
    var SL={done:'Done',running:'Running',review:'In review',todo:'Not started',blocked:'Blocked',warn:'Needs attention'};
    var flowSeq=0,calm=!!(window.matchMedia&&matchMedia('(prefers-reduced-motion: reduce)').matches),NSV='http://www.w3.org/2000/svg';
    function fq(r,s){return Array.prototype.slice.call(r.querySelectorAll(s))}
    function fnorm(n,i){var s=String(n.status||'');return{id:String(n.id!=null?n.id:'n'+i),label:String(n.label!=null?n.label:(n.id!=null?n.id:'')),sub:n.sub!=null?String(n.sub):'',
      detail:n.detail!=null?String(n.detail):'',status:SC[s]?s:'',group:n.group!=null&&n.group!==''?String(n.group):''}}
    cb.diagram=function(target,spec){var t=el(target);if(!t)return;spec=spec||{};
     var lr=(spec.direction||'LR')!=='TB',nodes=(spec.nodes||[]).map(fnorm);
     if(!nodes.length)return empty(t,'Empty diagram');
     var by={},edges=[],uid='cbf'+(++flowSeq);
     nodes.forEach(function(n,i){if(by[n.id]){n.id=n.id+'#'+i}by[n.id]=n;n._in=[];n._out=[];n._l=0;n._i=i});
     (spec.edges||[]).forEach(function(e){var o=Array.isArray(e)?{from:e[0],to:e[1],label:e[2]}:e,a=by[o.from],b=by[o.to];
      if(a&&b&&a!==b){edges.push({a:a,b:b,label:o.label?String(o.label):'',dashed:!!o.dashed,live:!!o.live});a._out.push(b);b._in.push(a)}});
     /* ---- layout: layers by longest path, ordered by barycentre, groups kept together ---- */
     for(var p=0;p<nodes.length;p++){var ch=false;edges.forEach(function(e){if(e.b._l<=e.a._l&&e.a._l<nodes.length){e.b._l=e.a._l+1;ch=true}});if(!ch)break}
     /* a node nothing feeds sits just before its first consumer, not stranded at the far left with a long arrow */
     nodes.forEach(function(n){if(!n._in.length&&n._out.length){var m=Math.min.apply(null,n._out.map(function(o){return o._l}))-1;if(m>n._l)n._l=m}});
     var layers=[];nodes.forEach(function(n){(layers[n._l]=layers[n._l]||[]).push(n)});layers=layers.filter(Boolean);
     layers.forEach(function(L,li){L.forEach(function(n){n._l=li})});
     function sweep(L,nb){L.forEach(function(n,i){n._p=i});L.forEach(function(n){var s=0,c=0;n[nb].forEach(function(m){s+=m._p;c++});n._b=c?s/c:n._p});
      L.sort(function(a,b){return a._b-b._b||a._p-b._p})}
     for(var it=0;it<3;it++){for(var i1=1;i1<layers.length;i1++){layers[i1-1].forEach(function(n,k){n._p=k});sweep(layers[i1],'_in')}
      for(var i2=layers.length-2;i2>=0;i2--){layers[i2+1].forEach(function(n,k){n._p=k});sweep(layers[i2],'_out')}}
     var gorder={},gn=0;nodes.forEach(function(n){if(n.group&&gorder[n.group]==null)gorder[n.group]=gn++});
     if(gn)layers.forEach(function(L){L.forEach(function(n,k){n._p=k});L.sort(function(a,b){var ga=a.group?gorder[a.group]:-1,gb=b.group?gorder[b.group]:-1;return ga-gb||a._p-b._p})});
     var anyLab=edges.some(function(e){return e.label});
     nodes.forEach(function(n){n.w=Math.max(150,Math.min(214,n.label.length*7.2+46));n.h=n.sub?64:48});
     var GM=lr?(anyLab?104:80):30,GC=lr?24:(anyLab?70:56),main=0,world={w:0,h:0};
     var ext=layers.map(function(L){return L.reduce(function(a,n){return a+(lr?n.h:n.w)+GC},-GC)}),maxExt=Math.max.apply(null,ext);
     layers.forEach(function(L,li){var thick=Math.max.apply(null,L.map(function(n){return lr?n.w:n.h})),cross=(maxExt-ext[li])/2;
      L.forEach(function(n){var along=lr?n.w:n.h;n.x=lr?main+(thick-n.w)/2:cross;n.y=lr?cross:main+(thick-n.h)/2;cross+=(lr?n.h:n.w)+GC});main+=thick+GM});
     main-=GM;world.w=(lr?main:maxExt);world.h=(lr?maxExt:main);
     var PAD=44;nodes.forEach(function(n){n.x+=PAD;n.y+=PAD});world.w+=PAD*2;world.h+=PAD*2;
     /* ---- DOM ---- */
     var wrap=document.createElement('div');wrap.className='cbf-wrap';
     var box=document.createElement('div');box.className='cbf';box.tabIndex=0;box.setAttribute('role','group');box.setAttribute('aria-label','Flow diagram: drag to pan, scroll with Command to zoom, click a node for detail');
     var base=spec.height?+spec.height:Math.max(380,Math.min(620,world.h*.9+60));box.style.height=base+'px';
     var wd=document.createElement('div');wd.className='cbf-world';
     var gl=document.createElement('div');wd.appendChild(gl);
     var svg=document.createElementNS(NSV,'svg');svg.setAttribute('class','cbf-edges');svg.setAttribute('width',world.w);svg.setAttribute('height',world.h);
     svg.innerHTML='<defs><marker id="'+uid+'a" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" class="cbf-ah"/></marker>'
      +'<marker id="'+uid+'b" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" class="cbf-ah on"/></marker></defs>';
     wd.appendChild(svg);var labs=document.createElement('div');wd.appendChild(labs);
     nodes.forEach(function(n){var d=document.createElement('div'),c=SC[n.status]||'var(--faint)';d.className='cbf-n'+(n.status==='running'?' run':'');
      d.style.cssText='left:'+n.x+'px;top:'+n.y+'px;width:'+n.w+'px;height:'+n.h+'px;--c:'+c;d.setAttribute('data-id',n.id);
      n._ask=n.label+(n.detail?' — '+n.detail:n.sub?' — '+n.sub:'')+(n._out.length?'. Feeds: '+n._out.map(function(m){return m.label}).join(', '):'')+(n._in.length?'. Fed by: '+n._in.map(function(m){return m.label}).join(', '):'');
      d.setAttribute('data-ask',n._ask);
      d.innerHTML='<i class="cbf-dot"></i><div class="cbf-t"><b></b>'+(n.sub?'<span></span>':'')+'</div>'+(n.group?'<em></em>':'');if(n.group)d.querySelector('em').textContent=n.group;
      d.querySelector('b').textContent=n.label;if(n.sub)d.querySelector('span').textContent=n.sub;n._el=d;wd.appendChild(d)});
     box.appendChild(wd);
     /* groups */
     var groups=[];Object.keys(gorder).forEach(function(g){var d=document.createElement('div');d.className='cbf-g';d.innerHTML='<span></span>';d.firstChild.textContent=g;gl.appendChild(d);groups.push({name:g,el:d})});
     /* legend */
     var used={};nodes.forEach(function(n){if(n.status)used[n.status]=1});var lg=spec.legend||{};
     if(Object.keys(used).length){var L=document.createElement('div');L.className='cbf-lg';Object.keys(SC).forEach(function(k){if(!used[k])return;var s=document.createElement('span');
      s.innerHTML='<i style="background:'+SC[k]+'"></i>';s.appendChild(document.createTextNode(lg[k]||SL[k]));L.appendChild(s)});box.appendChild(L)}
     /* controls */
     var ctl=document.createElement('div');ctl.className='cbf-ctl';
     [['+','Zoom in','in'],['\u2212','Zoom out','out'],['\u2922','Fit to screen','fit'],['\u26F6','Expand','big']].forEach(function(b){var x=document.createElement('button');x.type='button';x.textContent=b[0];x.title=b[1];x.setAttribute('aria-label',b[1]);x.setAttribute('data-a',b[2]);ctl.appendChild(x)});
     box.appendChild(ctl);
     var hint=document.createElement('div');hint.className='cbf-hint';hint.textContent='Drag to pan \u00B7 \u2318-scroll to zoom \u00B7 click a node';box.appendChild(hint);
     var panel=document.createElement('div');panel.className='cbf-panel';panel.hidden=true;box.appendChild(panel);
     var mini=null;if(nodes.length>6){mini=document.createElementNS(NSV,'svg');mini.setAttribute('class','cbf-mini');mini.setAttribute('viewBox','0 0 '+world.w+' '+world.h);mini.style.height=Math.round(Math.max(40,Math.min(110,160*world.h/world.w)))+'px';box.appendChild(mini)}
     wrap.appendChild(box);
     /* ---- walkthrough bar ---- */
     var steps=[];(spec.steps||[]).forEach(function(s){if(!s||!s.say)return;var o={say:String(s.say),pay:s.payload!=null?String(s.payload):''};
      if(s.from&&s.to&&by[s.from]&&by[s.to]&&by[s.from]!==by[s.to]){o.a=by[s.from];o.b=by[s.to];o.e=edges.filter(function(e){return e.a===o.a&&e.b===o.b})[0]||null;steps.push(o)}
      else if(s.node&&by[s.node]){o.n=by[s.node];steps.push(o)}});
     var bar=null,say,pay,num,bBack,bPlay,bNext,dots;
     if(steps.length){bar=document.createElement('div');bar.className='cbf-walk';
      bar.innerHTML='<div class="cbf-wt"><button type="button" data-a="back">Back</button><button type="button" data-a="play">Play</button><button type="button" data-a="next">Next</button><span class="cbf-dots"></span><span class="cbf-wn"></span></div><p class="cbf-say"></p><code class="cbf-pay"></code>';
      wrap.appendChild(bar);say=bar.querySelector('.cbf-say');pay=bar.querySelector('.cbf-pay');num=bar.querySelector('.cbf-wn');
      bBack=bar.querySelector('[data-a=back]');bPlay=bar.querySelector('[data-a=play]');bNext=bar.querySelector('[data-a=next]');dots=bar.querySelector('.cbf-dots');
      steps.forEach(function(s,i){var d=document.createElement('button');d.type='button';d.className='cbf-dt';d.setAttribute('aria-label','Step '+(i+1));d.onclick=function(){stop();go(i)};dots.appendChild(d)})}
     t.innerHTML='';t.appendChild(wrap);
     /* ---- drawing ---- */
     var edgeEls=[];
     function ends(e){var a=e.a,b=e.b,x1,y1,x2,y2,d,mx,my;
      if(lr&&b._l>a._l){x1=a.x+a.w;y1=a.y+a.h/2;x2=b.x;y2=b.y+b.h/2;var k=Math.max(40,(x2-x1)/2);d='M'+x1+' '+y1+'C'+(x1+k)+' '+y1+' '+(x2-k)+' '+y2+' '+x2+' '+y2;mx=(x1+x2)/2;my=(y1+y2)/2}
      else if(!lr&&b._l>a._l){x1=a.x+a.w/2;y1=a.y+a.h;x2=b.x+b.w/2;y2=b.y;var k2=Math.max(30,(y2-y1)/2);d='M'+x1+' '+y1+'C'+x1+' '+(y1+k2)+' '+x2+' '+(y2-k2)+' '+x2+' '+y2;mx=(x1+x2)/2;my=(y1+y2)/2}
      else{x1=a.x+a.w/2;y1=a.y+a.h;x2=b.x+b.w/2;y2=b.y+b.h;var dy=Math.max(y1,y2)+46;d='M'+x1+' '+y1+'C'+x1+' '+dy+' '+x2+' '+dy+' '+x2+' '+y2;mx=(x1+x2)/2;my=(Math.max(y1,y2)+dy)/2+8}
      return{d:d,mx:mx,my:my}}
     edges.forEach(function(e){var pth=document.createElementNS(NSV,'path');pth.setAttribute('class','cbf-e'+(e.dashed?' dash':'')+((e.live||e.a.status==='running')?' live':''));pth.setAttribute('marker-end','url(#'+uid+'a)');svg.appendChild(pth);e._p=pth;
      if(e.label){var l=document.createElement('div');l.className='cbf-el';l.textContent=e.label;labs.appendChild(l);e._l=l}});
     function redraw(){edges.forEach(function(e){var g=ends(e);e._p.setAttribute('d',g.d);if(e._l){e._l.style.left=g.mx+'px';e._l.style.top=g.my+'px'}});
      groups.forEach(function(g){var m=nodes.filter(function(n){return n.group===g.name}),x0=1e9,y0=1e9,x1=-1e9,y1=-1e9;
       m.forEach(function(n){x0=Math.min(x0,n.x);y0=Math.min(y0,n.y);x1=Math.max(x1,n.x+n.w);y1=Math.max(y1,n.y+n.h)});
       var bad=nodes.some(function(n){return n.group!==g.name&&n.x<x1+16&&n.x+n.w>x0-16&&n.y<y1+16&&n.y+n.h>y0-30});
       g.el.style.cssText='left:'+(x0-16)+'px;top:'+(y0-30)+'px;width:'+(x1-x0+32)+'px;height:'+(y1-y0+46)+'px;display:'+(bad?'none':'block');
       m.forEach(function(n){n._el.classList.toggle('tg',bad)})});
      if(mini){mini.innerHTML=nodes.map(function(n){return'<rect x="'+n.x+'" y="'+n.y+'" width="'+n.w+'" height="'+n.h+'" rx="10" fill="'+(SC[n.status]||'var(--faint)')+'"/>'}).join('')+'<rect class="cbf-vp" rx="6"/>';mini._vp=mini.querySelector('.cbf-vp')}
      view()}
     /* ---- camera ---- */
     var cam={x:0,y:0,k:1},touched=false;
     function view(anim){wd.style.transition=anim&&!calm?'transform .6s cubic-bezier(.22,.7,.2,1)':'none';wd.style.transform='translate('+cam.x+'px,'+cam.y+'px) scale('+cam.k+')';
      if(mini&&mini._vp){var cw=box.clientWidth,ch=box.clientHeight;mini._vp.setAttribute('x',-cam.x/cam.k);mini._vp.setAttribute('y',-cam.y/cam.k);mini._vp.setAttribute('width',cw/cam.k);mini._vp.setAttribute('height',ch/cam.k)}}
     function fit(set,pad,maxK,anim,minK){var cw=box.clientWidth,ch=box.clientHeight;if(!cw||!ch)return;var x0=1e9,y0=1e9,x1=-1e9,y1=-1e9;
      (set||nodes).forEach(function(n){x0=Math.min(x0,n.x);y0=Math.min(y0,n.y);x1=Math.max(x1,n.x+n.w);y1=Math.max(y1,n.y+n.h)});
      var bw=x1-x0,bh=y1-y0,k=Math.min(maxK,(cw-pad*2)/bw,(ch-pad*2)/bh);k=Math.max(k,minK||.3);
      cam.k=k;cam.x=(cw-bw*k)/2-x0*k;cam.y=(ch-bh*k)/2-y0*k;if(bw*k>cw-pad)cam.x=pad-x0*k;view(anim)}
     function zoomAt(f,px,py,anim){var k=Math.max(.25,Math.min(2.2,cam.k*f));f=k/cam.k;cam.x=px-(px-cam.x)*f;cam.y=py-(py-cam.y)*f;cam.k=k;view(anim)}
     function centre(n,anim){var cw=box.clientWidth,ch=box.clientHeight;cam.x=cw*(panel.hidden?.5:.36)-(n.x+n.w/2)*cam.k;cam.y=ch/2-(n.y+n.h/2)*cam.k;view(anim)}
     /* open at a readable size: the whole graph if that is still legible, else its start (the minimap and Fit show the rest) */
     function home(anim){fit(nodes,28,1,false,.2);if(cam.k<.62){var x0=1e9,y0=1e9,y1=-1e9,ch=box.clientHeight;nodes.forEach(function(n){if(n._l<2){x0=Math.min(x0,n.x);y0=Math.min(y0,n.y);y1=Math.max(y1,n.y+n.h)}});
       cam.k=.85;cam.x=36-x0*.85;cam.y=Math.max(20,ch/2-((y0+y1)/2)*.85)}view(anim)}
     function overview(anim){fit(nodes,28,1,anim,.2)}
     /* ---- selection ---- */
     var sel=null,cur=-1,timer=null;
     function paint(on,seen,hot,done){box.classList.toggle('cbf-focus',!!on);
      nodes.forEach(function(n){n._el.classList.toggle('on',!!on&&on.indexOf(n)>=0);n._el.classList.toggle('seen',!!seen&&seen.indexOf(n)>=0&&on.indexOf(n)<0);n._el.classList.toggle('sel',n===sel)});
      edges.forEach(function(e){var h=hot&&hot.indexOf(e)>=0;e._p.classList.toggle('hot',h);e._p.classList.toggle('done',!!done&&done.indexOf(e)>=0);e._p.setAttribute('marker-end','url(#'+uid+(h?'b':'a')+')')})}
     function clearPacket(){fq(svg,'.cbf-pkt').forEach(function(p){p.remove()})}
     function select(n,pan){stop();cur=-1;sel=n;clearPacket();if(bar)render();
      if(!n){panel.hidden=true;paint(null);return}
      var nb=[n].concat(n._in,n._out),hot=edges.filter(function(e){return e.a===n||e.b===n});paint(nb,null,hot);
      panel.innerHTML='<button type="button" class="cbf-x" aria-label="Close">\u00D7</button><h4></h4><div class="cbf-st"></div><p></p><div class="cbf-rel"></div>';
      panel.querySelector('h4').textContent=n.label;var st=panel.querySelector('.cbf-st');
      if(n.status){st.innerHTML='<i style="background:'+SC[n.status]+'"></i>';st.appendChild(document.createTextNode(lg[n.status]||SL[n.status]))}else st.hidden=true;
      var tx=n.detail||n.sub;panel.querySelector('p').textContent=tx;panel.querySelector('p').hidden=!tx;
      var rel=panel.querySelector('.cbf-rel');
      [['Fed by',n._in],['Feeds',n._out]].forEach(function(r){if(!r[1].length)return;var h=document.createElement('div');h.className='cbf-rl';h.textContent=r[0];rel.appendChild(h);
       r[1].forEach(function(m){var b=document.createElement('button');b.type='button';b.className='cbf-chip';b.textContent=m.label;b.onclick=function(){select(m);centre(m,true)};rel.appendChild(b)})});
      panel.hidden=false;panel.querySelector('.cbf-x').onclick=function(){select(null)};if(pan)centre(n,true)}
     /* ---- walkthrough ---- */
     function render(){if(!bar)return;var s=cur>=0?steps[cur]:null;
      num.textContent=s?'Step '+(cur+1)+' of '+steps.length:steps.length+' steps';
      say.textContent=s?s.say:'Walk through it hop by hop: press Next or Play.';pay.textContent=s?s.pay:'';
      bBack.disabled=cur<0;bNext.disabled=cur>=steps.length-1;bPlay.textContent=timer?'Pause':(cur>=steps.length-1?'Replay':'Play');
      fq(dots,'.cbf-dt').forEach(function(d,i){d.classList.toggle('on',i===cur);d.classList.toggle('past',i<cur)})}
     function stop(){if(timer){clearInterval(timer);timer=null}}
     function go(i){if(!bar)return;cur=Math.max(-1,Math.min(steps.length-1,i));sel=null;panel.hidden=true;clearPacket();touched=true;
      if(cur<0){paint(null);home(true);render();return}
      var s=steps[cur],on=s.n?[s.n]:[s.a,s.b],seen=[],done=[];
      steps.forEach(function(q,j){if(j<cur){(q.n?[q.n]:[q.a,q.b]).forEach(function(m){if(seen.indexOf(m)<0)seen.push(m)});if(q.e)done.push(q.e)}});
      paint(on,seen,s.e?[s.e]:null,done);fit(on,90,1.05,true,.5);render();
      if(s.e){var c=document.createElementNS(NSV,'circle');c.setAttribute('r','6');c.setAttribute('class','cbf-pkt');svg.appendChild(c);
       if(calm){var pt=s.e._p.getPointAtLength(s.e._p.getTotalLength());c.setAttribute('cx',pt.x);c.setAttribute('cy',pt.y)}
       else{var a=document.createElementNS(NSV,'animateMotion');a.setAttribute('dur','1s');a.setAttribute('begin','0.35s');a.setAttribute('fill','freeze');a.setAttribute('path',s.e._p.getAttribute('d'));c.setAttribute('opacity','0');
        c.innerHTML='<set attributeName="opacity" to="1" begin="0.35s" fill="freeze"/>';c.appendChild(a)}}}
     if(bar){bBack.onclick=function(){stop();go(cur-1)};bNext.onclick=function(){stop();go(cur+1)};
      bPlay.onclick=function(){if(timer){stop();render();return}if(cur>=steps.length-1)cur=-1;
       timer=setInterval(function(){if(cur>=steps.length-1){stop();render();return}go(cur+1)},2800);go(cur+1)};render()}
     /* ---- pointer: pan the background, drag a node, click to select ---- */
     var drag=null;
     function nodeAt(e){var n=e.target.closest&&e.target.closest('.cbf-n');return n?by[n.getAttribute('data-id')]||nodes.filter(function(m){return m._el===n})[0]:null}
     box.addEventListener('pointerdown',function(e){if(e.button!==0||e.metaKey||e.target.closest('.cbf-ctl,.cbf-panel,.cbf-mini,.cbf-lg'))return;
      drag={n:nodeAt(e),x:e.clientX,y:e.clientY,cx:cam.x,cy:cam.y,moved:false,nx:0,ny:0};if(drag.n){drag.nx=drag.n.x;drag.ny=drag.n.y}
      try{box.setPointerCapture(e.pointerId)}catch(_){}});
     box.addEventListener('pointermove',function(e){if(!drag)return;var dx=e.clientX-drag.x,dy=e.clientY-drag.y;
      if(!drag.moved&&Math.abs(dx)+Math.abs(dy)<4)return;if(!drag.moved){drag.moved=true;touched=true;box.classList.add('cbf-grab')}
      if(drag.n){drag.n.x=drag.nx+dx/cam.k;drag.n.y=drag.ny+dy/cam.k;drag.n._el.style.left=drag.n.x+'px';drag.n._el.style.top=drag.n.y+'px';redraw()}
      else{cam.x=drag.cx+dx;cam.y=drag.cy+dy;view()}});
     function up(e){if(!drag)return;var d=drag;drag=null;box.classList.remove('cbf-grab');if(d.moved)return;
      if(d.n)select(sel===d.n?null:d.n);else if(sel)select(null);else if(cur>=0){stop();go(-1)}}
     box.addEventListener('pointerup',up);box.addEventListener('pointercancel',function(){drag=null;box.classList.remove('cbf-grab')});
     box.addEventListener('wheel',function(e){if(!(e.ctrlKey||e.metaKey))return;e.preventDefault();touched=true;var r=box.getBoundingClientRect();
      zoomAt(Math.exp(-e.deltaY*(e.ctrlKey&&!e.metaKey?.01:.004)),e.clientX-r.left,e.clientY-r.top)},{passive:false});
     ctl.addEventListener('click',function(e){var b=e.target.closest('button');if(!b)return;touched=true;var a=b.getAttribute('data-a'),cw=box.clientWidth,ch=box.clientHeight;
      if(a==='in')zoomAt(1.3,cw/2,ch/2,true);else if(a==='out')zoomAt(1/1.3,cw/2,ch/2,true);else if(a==='fit')overview(true);
      else{var big=box.classList.toggle('cbf-big');b.title=big?'Collapse':'Expand';box.style.height=big?Math.max(base,Math.round(innerHeight*.82))+'px':base+'px';setTimeout(function(){home(true)},30)}});
     if(mini){var mv=function(e){var r=mini.getBoundingClientRect(),s=world.w/r.width;cam.x=box.clientWidth/2-(e.clientX-r.left)*s*cam.k;cam.y=box.clientHeight/2-(e.clientY-r.top)*s*cam.k;touched=true;view()};
      var md=false;mini.addEventListener('pointerdown',function(e){md=true;try{mini.setPointerCapture(e.pointerId)}catch(_){}mv(e)});mini.addEventListener('pointermove',function(e){if(md)mv(e)});mini.addEventListener('pointerup',function(){md=false})}
     box.addEventListener('keydown',function(e){var cw=box.clientWidth,ch=box.clientHeight,k=e.key;
      if(k==='+'||k==='='){zoomAt(1.25,cw/2,ch/2,true)}else if(k==='-'){zoomAt(.8,cw/2,ch/2,true)}else if(k==='0'){home(true)}
      else if(k==='Escape'){stop();select(null);go(-1)}else if(bar&&k==='ArrowRight'){stop();go(cur+1)}else if(bar&&k==='ArrowLeft'){stop();go(cur-1)}});
     redraw();home(false);paint(null);
     if(window.ResizeObserver)new ResizeObserver(function(){if(!touched)home(false);else view()}).observe(box);
     hint.style.opacity=1;setTimeout(function(){hint.style.opacity=0},5200);
     t.__flow={select:function(id){select(by[id]||null,true)},go:go,fit:function(){home(false)},nodes:nodes,edges:edges,camera:cam}};
    """#

    static let css = #"""
    .cbf-wrap{margin:10px 0 18px}
    .cbf{position:relative;overflow:hidden;border:1px solid var(--line2);border-radius:12px;background-color:var(--bg);cursor:grab;outline:none;touch-action:none;user-select:none;-webkit-user-select:none;
      background-image:radial-gradient(var(--line) 1px,transparent 1.2px);background-size:22px 22px}
    .cbf.cbf-grab{cursor:grabbing}.cbf:focus-visible{border-color:var(--accent)}
    .cbf-world{position:absolute;left:0;top:0;transform-origin:0 0;will-change:transform}
    .cbf-edges{position:absolute;left:0;top:0;overflow:visible;pointer-events:none}
    .cbf-e{fill:none;stroke:var(--line2);stroke-width:1.7;stroke-linecap:round;transition:opacity .25s,stroke .25s}
    .cbf-e.dash{stroke-dasharray:6 6}.cbf-e.live{stroke:var(--dim);stroke-dasharray:5 7;animation:cbfdash 1.1s linear infinite}
    .cbf-ah{fill:var(--dim)}.cbf-ah.on{fill:var(--accent)}
    @keyframes cbfdash{to{stroke-dashoffset:-12}}
    .cbf-g{position:absolute;border:1.5px dashed var(--line2);border-radius:16px;background:var(--subtle);pointer-events:none}
    .cbf-g span{position:absolute;left:14px;top:8px;font:600 10.5px/1 var(--font);letter-spacing:.07em;text-transform:uppercase;color:var(--dim)}
    .cbf-n{position:absolute;display:flex;align-items:center;gap:10px;padding:0 12px 0 14px;border-radius:11px;background:var(--panel);border:1px solid var(--line2);
      box-shadow:inset 3px 0 0 var(--c),0 2px 8px rgba(0,0,0,.16);cursor:pointer;transition:opacity .25s,border-color .2s,box-shadow .2s}
    .cbf-n:hover{border-color:var(--dim)}
    .cbf-n em{display:none;position:absolute;left:12px;top:-8px;font:600 9px/1 var(--font);font-style:normal;letter-spacing:.06em;text-transform:uppercase;color:var(--dim);background:var(--bg);border:1px solid var(--line);border-radius:999px;padding:3px 7px}
    .cbf-n.tg em{display:block}
    .cbf-dot{flex:none;width:9px;height:9px;border-radius:50%;background:var(--c)}
    .cbf-n.run .cbf-dot{animation:cbfpulse 1.8s ease-out infinite}
    @keyframes cbfpulse{0%{box-shadow:0 0 0 0 rgba(92,133,255,.5)}80%,100%{box-shadow:0 0 0 8px rgba(92,133,255,0)}}
    .cbf-t{min-width:0;display:flex;flex-direction:column;gap:2px}
    .cbf-t b{font:600 13px/1.25 var(--font);color:var(--text);display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
    .cbf-t span{font:11.5px/1.3 var(--font);color:var(--dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
    .cbf-el{position:absolute;transform:translate(-50%,-50%);font:500 11px/1 var(--font);color:var(--dim);background:var(--bg);border:1px solid var(--line);border-radius:999px;padding:3px 8px;white-space:nowrap;pointer-events:none}
    .cbf-focus .cbf-n{opacity:.3}.cbf-focus .cbf-n.on,.cbf-focus .cbf-n.seen{opacity:1}.cbf-focus .cbf-n.seen{opacity:.7}
    .cbf-n.sel,.cbf-focus .cbf-n.on{border-color:var(--accent);box-shadow:inset 3px 0 0 var(--c),0 0 0 1px var(--accent),0 4px 16px rgba(0,0,0,.22)}
    .cbf-focus .cbf-e{opacity:.15}.cbf-focus .cbf-e.done{opacity:.7;stroke:var(--dim)}
    .cbf-focus .cbf-e.hot{opacity:1;stroke:var(--accent);stroke-width:2.6;stroke-dasharray:none;animation:none}
    .cbf-pkt{fill:var(--accent);filter:drop-shadow(0 0 5px var(--accent))}
    .cbf-lg{position:absolute;left:12px;top:10px;display:flex;flex-wrap:wrap;gap:4px 14px;max-width:70%;font:11.5px/1 var(--font);color:var(--dim);pointer-events:none}
    .cbf-lg span{display:inline-flex;align-items:center;gap:6px}.cbf-lg i{width:8px;height:8px;border-radius:50%}
    .cbf-ctl{position:absolute;left:12px;bottom:12px;display:flex;flex-direction:column;border:1px solid var(--line2);border-radius:9px;overflow:hidden;background:var(--panel)}
    .cbf-ctl button{width:30px;height:28px;border:0;border-bottom:1px solid var(--line);background:transparent;color:var(--text);font:15px/1 var(--font);cursor:pointer}
    .cbf-ctl button:last-child{border-bottom:0}.cbf-ctl button:hover{background:var(--panel2)}
    .cbf-hint{position:absolute;left:50%;bottom:10px;transform:translateX(-50%);font:11.5px/1 var(--font);color:var(--dim);background:var(--panel);border:1px solid var(--line);border-radius:999px;padding:6px 12px;pointer-events:none;transition:opacity .6s;white-space:nowrap}
    .cbf-panel{position:absolute;right:12px;top:12px;width:min(300px,calc(100% - 24px));max-height:calc(100% - 24px);overflow:auto;padding:14px 16px;border:1px solid var(--line2);border-radius:12px;background:var(--panel);box-shadow:0 8px 28px rgba(0,0,0,.3);cursor:default;user-select:text;-webkit-user-select:text}
    .cbf-panel h4{margin:0 24px 6px 0;font:600 14.5px/1.3 var(--font);color:var(--text)}
    .cbf-panel p{margin:8px 0 0;font:13px/1.5 var(--font);color:var(--text)}
    .cbf-st{display:inline-flex;align-items:center;gap:6px;font:12px/1 var(--font);color:var(--dim)}.cbf-st i{width:8px;height:8px;border-radius:50%}
    .cbf-x{position:absolute;right:8px;top:6px;border:0;background:transparent;color:var(--dim);font-size:19px;cursor:pointer}
    .cbf-rl{margin:12px 0 4px;font:600 10.5px/1 var(--font);letter-spacing:.06em;text-transform:uppercase;color:var(--dim)}
    .cbf-chip{display:inline-block;margin:0 5px 5px 0;padding:4px 9px;border:1px solid var(--line2);border-radius:999px;background:transparent;color:var(--text);font:12px/1.2 var(--font);cursor:pointer}
    .cbf-chip:hover{border-color:var(--accent)}
    .cbf-mini{position:absolute;right:12px;bottom:12px;width:160px;border:1px solid var(--line2);border-radius:9px;background:var(--panel);opacity:.92;cursor:pointer}
    .cbf-mini rect{opacity:.55}.cbf-mini .cbf-vp{fill:var(--accent);fill-opacity:.1;stroke:var(--accent);stroke-width:12;opacity:1}
    .cbf-panel:not([hidden])~.cbf-mini{display:none}
    .cbf-walk{margin-top:10px;padding:12px 14px;border:1px solid var(--line2);border-radius:12px;background:var(--panel)}
    .cbf-wt{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
    .cbf-wt>button{font:500 12.5px var(--font);color:var(--text);background:transparent;border:1px solid var(--line2);border-radius:8px;padding:5px 13px;cursor:pointer}
    .cbf-wt>button:hover:not(:disabled){border-color:var(--accent)}.cbf-wt>button:disabled{opacity:.4;cursor:default}
    .cbf-dots{display:flex;gap:5px;margin:0 6px}.cbf-dt{width:9px;height:9px;padding:0;border-radius:50%;border:1.5px solid var(--dim);background:transparent;cursor:pointer}
    .cbf-dt.past{background:var(--dim)}.cbf-dt.on{background:var(--accent);border-color:var(--accent);transform:scale(1.25)}
    .cbf-wn{margin-left:auto;font:12px var(--font);color:var(--dim)}
    .cbf-say{margin:10px 0 2px;font:14.5px/1.5 var(--font);color:var(--text);min-height:22px}
    .cbf-pay{display:block;margin-top:6px;padding:6px 10px;border-radius:7px;background:var(--subtle);font:12px var(--mono);word-break:break-all}.cbf-pay:empty{display:none}
    @media (prefers-reduced-motion:reduce){.cbf-e.live,.cbf-n.run .cbf-dot{animation:none}}
    """#
}
