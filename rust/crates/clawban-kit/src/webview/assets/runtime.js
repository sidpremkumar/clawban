(function(){
var post=function(m){try{window.webkit.messageHandlers.clawban.postMessage(m)}catch(e){}};
var pending={},seq=0,listeners=[],refreshers=[];
// A thin bar across the top while any query is out (after a short delay, so cached answers don't flash it).
var busy=function(){document.documentElement.classList.toggle('cb-busy',Object.keys(pending).length>0)};
var skel=function(t,h){t.innerHTML='<div class="cb-skel" style="--h:'+(h||120)+'px"></div>'};
var PAL=[{{palette}}];
var esc=function(s){return String(s).replace(/[&<>"']/g,function(c){return{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]})};
var num=function(n){n=+n;if(!isFinite(n))return'–';var a=Math.abs(n);if(a>=1e9)return(n/1e9).toFixed(1)+'B';if(a>=1e6)return(n/1e6).toFixed(1)+'M';if(a>=1e4)return(n/1e3).toFixed(1)+'k';return a>=100?String(Math.round(n)):String(+n.toFixed(2))};
var timeFmt=function(t){var d=new Date(t);return d.getHours()+':'+('0'+d.getMinutes()).slice(-2)};
var el=function(x){return typeof x==='string'?document.querySelector(x):x};
var cb=window.clawban={
  board:window.__clawbanBoard||null,
  palette:PAL,
  onBoard:function(fn){listeners.push(fn);if(cb.board)fn(cb.board)},
  query:function(name,opts){return new Promise(function(res,rej){var id=++seq;pending[id]={res:res,rej:rej};busy();post({type:'query',id:id,name:name,range:(opts&&opts.range)||'1h'})})},
  live:function(name,opts,fn){if(typeof opts==='function'){fn=opts;opts={}}opts=opts||{};var every=Math.max(15,opts.every||60)*1000;
    var run=function(){var host=opts.el&&el(opts.el);if(host&&!host.firstElementChild)skel(host,opts.height);
      var done=function(){if(host&&host.querySelector('.cb-skel'))host.innerHTML=''};
      cb.query(name,opts).then(function(r){fn(r,null);done()},function(e){if(host&&host.querySelector('.cb-skel'))empty(host,"Couldn't load: "+(e&&e.message||e));fn(null,e)})};refreshers.push(run);run();var t=setInterval(function(){if(!document.hidden)run()},every);return function(){clearInterval(t)}},
  open:function(link){post({type:'open',link:String(link)})},
  fmt:{num:num,time:timeFmt},
  esc:esc,
  skeleton:function(target,o){var t=el(target);if(t)skel(t,o&&o.height)},
  chart:{},
};
window.__clawbanBoard=function(b){cb.board=b;listeners.forEach(function(f){try{f(b)}catch(e){console.error(e)}})};
window.__clawbanRefresh=function(){refreshers.forEach(function(f){f()})};
window.__clawbanBusy=function(){return Object.keys(pending).length};
window.__clawbanReply=function(id,ok,payload){var p=pending[id];if(!p)return;delete pending[id];busy();ok?p.res(payload):p.rej(new Error(payload))};
document.addEventListener('click',function(e){var a=e.target.closest&&e.target.closest('a[href]');if(!a)return;var h=a.getAttribute('href');
  if(/^(https?:|clawban:)/.test(h)){e.preventDefault();post({type:'open',link:h})}},true);
var empty=function(t,msg){t.innerHTML='<div class="cb-empty">'+esc(msg||'No data')+'</div>'};
var legend=function(names){return'<div class="cb-legend">'+names.map(function(n,i){return'<span><i style="background:'+PAL[i%PAL.length]+'"></i>'+esc(n)+'</span>'}).join('')+'</div>'};
// chart.line(el, result | {series:[{name,points:[[t,v]]}]}, {area, height})
// Drawn at the container's real pixel width (so text stays 10-11px in a narrow card) and redrawn when it resizes.
// Hovering shows a line that follows the mouse with each series' value at that time.
var innerWidth=function(t){var cs=getComputedStyle(t);return t.clientWidth-parseFloat(cs.paddingLeft||0)-parseFloat(cs.paddingRight||0)};
var fullTime=function(t){return new Date(t).toLocaleString([],{month:'short',day:'numeric',hour:'numeric',minute:'2-digit'})};
cb.chart.line=function(target,data,o){var t=el(target);o=o||{};if(!t)return;if(data==null)return skel(t,o.height||220);var series=data&&data.series;
  if(data&&data.rows&&data.columns){series=data.columns.slice(1).map(function(n,i){return{name:n,points:data.rows.map(function(r){return[r[0],r[i+1]]})}})}
  if(!series||!series.length||!series[0].points.length)return empty(t);
  var cw=innerWidth(t);t.__cbW=cw;
  if(!t.__cbRO&&typeof ResizeObserver!=='undefined'){t.__cbRO=new ResizeObserver(function(){if(t.__cbArgs&&Math.abs(innerWidth(t)-t.__cbW)>6)cb.chart.line(t,t.__cbArgs[0],t.__cbArgs[1])});t.__cbRO.observe(t)}
  t.__cbArgs=[data,o];if(getComputedStyle(t).position==='static')t.style.position='relative';
  var W=Math.max(220,Math.round(cw||720)),H=o.height||220,L=46,R=14,T=10,B=22,xs=[],mn=Infinity,mx=-Infinity;
  series.forEach(function(s){s.points.forEach(function(p){xs.push(p[0]);if(p[1]!=null){mn=Math.min(mn,p[1]);mx=Math.max(mx,p[1])}})});
  var x0=Math.min.apply(null,xs),x1=Math.max.apply(null,xs);if(o.zero!==false&&mn>0)mn=0;if(mx===mn)mx=mn+1;
  var X=function(x){return L+(x1===x0?0:(x-x0)/(x1-x0))*(W-L-R)},Y=function(v){return T+(1-(v-mn)/(mx-mn))*(H-T-B)};
  var g='';for(var i=0;i<=4;i++){var v=mn+(mx-mn)*i/4,y=Y(v);g+='<line x1="'+L+'" x2="'+(W-R)+'" y1="'+y+'" y2="'+y+'" style="stroke:var(--line)"/><text x="'+(L-6)+'" y="'+(y+4)+'" text-anchor="end" font-size="11" style="fill:var(--dim)">'+num(v)+'</text>'}
  for(var j=0;j<=4;j++){var tx=x0+(x1-x0)*j/4;g+='<text x="'+X(tx)+'" y="'+(H-6)+'" text-anchor="middle" font-size="11" style="fill:var(--dim)">'+timeFmt(tx)+'</text>'}
  series.forEach(function(s,k){var c=PAL[k%PAL.length],d='';s.points.forEach(function(p,i){if(p[1]==null)return;d+=(d&&s.points[i-1]&&s.points[i-1][1]!=null?'L':'M')+X(p[0]).toFixed(1)+' '+Y(p[1]).toFixed(1)});
    if(o.area&&series.length===1)g+='<path d="'+d+' L'+X(x1)+' '+Y(mn)+' L'+X(x0)+' '+Y(mn)+'Z" fill="'+c+'" opacity=".15"/>';
    g+='<path d="'+d+'" fill="none" stroke="'+c+'" stroke-width="1.8" stroke-linejoin="round"/>'});
  g+='<line class="cb-x" y1="'+T+'" y2="'+(H-B)+'" style="stroke:var(--dim);stroke-dasharray:3 3;display:none"/>';
  series.forEach(function(s,k){g+='<circle class="cb-dot" r="3.5" style="fill:'+PAL[k%PAL.length]+';stroke:var(--bg);stroke-width:1.5;display:none"/>'});
  t.innerHTML='<svg class="cb-chart" viewBox="0 0 '+W+' '+H+'">'+g+'</svg><div class="cb-tip" style="display:none"></div>'+(series.length>1?legend(series.map(function(s){return s.name})):'');
  var svg=t.querySelector('svg'),vline=svg.querySelector('.cb-x'),dots=svg.querySelectorAll('.cb-dot'),tip=t.querySelector('.cb-tip');
  var nearest=function(pts,x){var best=null,bd=Infinity;pts.forEach(function(p){if(p[1]==null)return;var d=Math.abs(p[0]-x);if(d<bd){bd=d;best=p}});return best};
  var hide=function(){vline.style.display='none';tip.style.display='none';dots.forEach(function(d){d.style.display='none'})};
  svg.addEventListener('mouseleave',hide);
  svg.addEventListener('mousemove',function(e){var r=svg.getBoundingClientRect(),k=W/r.width,mx_=(e.clientX-r.left)*k;
    if(mx_<L||mx_>W-R)return hide();
    var xv=x0+(mx_-L)/(W-L-R)*(x1-x0),snap=null,bd=Infinity;
    series.forEach(function(s){var p=nearest(s.points,xv);if(p&&Math.abs(p[0]-xv)<bd){bd=Math.abs(p[0]-xv);snap=p[0]}});
    if(snap==null)return hide();
    var sx=X(snap);vline.setAttribute('x1',sx);vline.setAttribute('x2',sx);vline.style.display='';
    var rows='';series.forEach(function(s,i){var p=nearest(s.points,snap);
      if(p&&Math.abs(p[0]-snap)<=Math.abs(x1-x0)/Math.max(1,s.points.length-1)*1.5){dots[i].setAttribute('cx',sx);dots[i].setAttribute('cy',Y(p[1]));dots[i].style.display='';
        rows+='<div><i style="background:'+PAL[i%PAL.length]+'"></i>'+(series.length>1||s.name?esc(s.name||''):'')+'<span>'+num(p[1])+'</span></div>'}else dots[i].style.display='none'});
    tip.innerHTML='<b>'+esc(fullTime(snap))+'</b>'+rows;tip.style.display='';
    var px=sx/k,tw=tip.offsetWidth,left=svg.offsetLeft+px+12;if(px+12+tw>r.width)left=svg.offsetLeft+px-tw-12;
    tip.style.left=Math.max(0,left)+'px';tip.style.top=(svg.offsetTop+8)+'px'})};
// chart.bar(el, [{label,value,color?}] | {rows:[[label,value]]})
cb.chart.bar=function(target,items,o){var t=el(target);o=o||{};if(!t)return;if(items==null)return skel(t,o.height||120);
  if(items&&items.rows)items=items.rows.map(function(r){return{label:r[0],value:r[1]}});
  if(!items||!items.length)return empty(t);var mx=Math.max.apply(null,items.map(function(i){return i.value}))||1;
  t.innerHTML=items.map(function(it,i){return'<div style="display:grid;grid-template-columns:minmax(80px,30%) 1fr 56px;gap:10px;align-items:center;margin:5px 0;font-size:12px"><span class="dim" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">'+esc(it.label)+'</span><div class="bar"><i style="width:'+Math.max(1,it.value/mx*100)+'%;background:'+(it.color||PAL[i%PAL.length])+'"></i></div><span class="mono" style="text-align:right">'+num(it.value)+'</span></div>'}).join('')};
// chart.donut(el, [{label,value,color?}], {center})
cb.chart.donut=function(target,items,o){var t=el(target);o=o||{};if(!t)return;if(items==null)return skel(t,o.height||160);var tot=(items||[]).reduce(function(a,i){return a+i.value},0);if(!tot)return empty(t);
  var r=52,c=2*Math.PI*r,off=0,g='';items.forEach(function(it,i){var f=it.value/tot*c;g+='<circle cx="70" cy="70" r="'+r+'" fill="none" stroke="'+(it.color||PAL[i%PAL.length])+'" stroke-width="16" stroke-dasharray="'+f+' '+(c-f)+'" stroke-dashoffset="'+(-off)+'" transform="rotate(-90 70 70)"/>';off+=f});
  t.innerHTML='<div class="row" style="gap:18px"><svg width="140" height="140" viewBox="0 0 140 140">'+g+'<text x="70" y="75" text-anchor="middle" font-size="20" font-weight="650" style="fill:var(--text)">'+esc(o.center!=null?o.center:num(tot))+'</text></svg><div>'+items.map(function(it,i){return'<div style="font-size:12px;margin:3px 0"><i style="display:inline-block;width:8px;height:8px;border-radius:2px;margin-right:7px;background:'+(it.color||PAL[i%PAL.length])+'"></i>'+esc(it.label)+' <span class="dim mono">'+num(it.value)+'</span></div>'}).join('')+'</div></div>'};
// diagram(el, spec): the interactive flow in CanvasFlow.swift
{{flow}}
})();
