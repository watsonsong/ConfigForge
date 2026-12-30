export const site = 'https://watsonsong.github.io/ConfigForge/';
export const card = 'configforge-banner.png';

// The manual and standalone chapters share one remote image. Reading the
// offline HTML does not require downloading the card or loading a renderer.
export function metadata(title, description, canonical, lang) {
  const attr = text => text.replaceAll('&','&amp;').replaceAll('"','&quot;')
    .replaceAll('<','&lt;').replaceAll('>','&gt;');
  const alt = lang==='en' ? 'ConfigForge · Build game configs from spreadsheets' : 'ConfigForge · 从表格生成游戏配置';
  const values = {
    'og:type':canonical===site || canonical===site+lang+'/' ? 'website' : 'article',
    'og:locale':lang==='en'?'en_US':'zh_CN', 'og:site_name':'ConfigForge',
    'og:title':title,'og:description':description,'og:url':canonical,
    'og:image':site+card,'og:image:type':'image/png','og:image:width':'1280','og:image:height':'640',
    'og:image:alt':alt,'twitter:card':'summary_large_image','twitter:image':site+card,'twitter:image:alt':alt
  };
  return ['<title>'+attr(title)+'</title>', '<meta name="description" content="'+attr(description)+'">',
    '<link rel="canonical" href="'+canonical+'">',
    ...Object.entries(values).map(([key,value])=>'<meta '+(key.startsWith('og:')?'property':'name')+
      '="'+key+'" content="'+attr(value)+'">')].join('\n');
}
