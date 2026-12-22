(function(){
  var rgb=function(s){var m=s&&s.match(/rgba?\(([^)]+)\)/);if(!m)return null;var p=m[1].split(/[\s,\/]+/).filter(Boolean).map(parseFloat);return{r:p[0],g:p[1],b:p[2],a:p.length>3?p[3]:1}};
  var lin=function(v){v/=255;return v<=.03928?v/12.92:Math.pow((v+.055)/1.055,2.4)};
  var lum=function(c){return .2126*lin(c.r)+.7152*lin(c.g)+.0722*lin(c.b)};
  var over=function(f,b){return{r:f.r*f.a+b.r*(1-f.a),g:f.g*f.a+b.g*(1-f.a),b:f.b*f.a+b.b*(1-f.a),a:1}};
  var ratio=function(a,b){var x=lum(a),y=lum(b);return(Math.max(x,y)+.05)/(Math.min(x,y)+.05)};
  var page=function(){var c=rgb(getComputedStyle(document.body).backgroundColor);if(c&&c.a>=.5)return c;
    c=rgb(getComputedStyle(document.documentElement).backgroundColor);return c&&c.a>=.5?c:{r:128,g:128,b:128,a:1}};
  var bgOf=function(e,pg){for(;e&&e.nodeType===1&&e!==document.body;e=e.parentElement){var c=rgb(getComputedStyle(e).backgroundColor);if(c&&c.a>=.5)return over(c,pg)}return pg};
  var hasText=function(e){for(var n=e.firstChild;n;n=n.nextSibling)if(n.nodeType===3&&n.nodeValue.trim())return true;return false};
  var fix=function(){if(!document.body)return;var pg=page(),all=document.body.getElementsByTagName('*');
    for(var i=0;i<all.length;i++){var e=all[i];if(e.namespaceURI!=='http://www.w3.org/1999/xhtml'||!hasText(e))continue;
      var fg=rgb(getComputedStyle(e).color);if(!fg)continue;var b=bgOf(e,pg);
      if(ratio(over(fg,b),b)<2.2)e.style.setProperty('color',lum(b)>.4?'rgba(24,24,28,.9)':'rgba(248,248,250,.92)','important')}};
  var queued=false,later=function(){if(queued)return;queued=true;setTimeout(function(){queued=false;fix()},30)};
  document.addEventListener('DOMContentLoaded',function(){fix();new MutationObserver(later).observe(document.body,{childList:true,subtree:true,characterData:true})});
  window.__clawbanFixContrast=fix;
})();
