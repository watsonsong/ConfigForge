(() => {
  /* finder */
  const recipeIds = /* recipeIds */{};
  const commandFlags = /* commandFlags */{};
  const glossary = /* glossary */[];
  const english = () => document.documentElement.lang === 'en';
  const local = document.querySelector('#contents');
  const base = local ? '' : document.currentScript.dataset.base;
  const label = (zh,english) => document.documentElement.lang === 'en' ? english : zh;
  const make = (parent,tag,text,cls) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    parent.append(node);
    return node;
  };

  // Only display trusted commands from the guide. Never execute manifest contents.
  const [build, ...reads] = /* swordCommands */[];
  const quickStarts = local ? document.querySelectorAll('article[data-page$="/quick-start/"]') :
    document.querySelector('link[rel=canonical]')?.href.endsWith('/quick-start/') ? [document.querySelector('main')] : [];
  for (const article of quickStarts) {
    const en = local ? article.lang === 'en' : english();
    const t = (zh,us) => en ? us : zh;
    const box = make(article,'details','','packageCheck');
    article.querySelector('h1').after(box);
    make(box,'summary',t('检查示例或 Runtime 包','Check an examples or Runtime package'));
    const label = make(box,'label',t('选择 examples.json 或 runtime.json，仅在本机读取。','Select examples.json or runtime.json. It stays on your device.'));
    const file = make(label,'input');
    file.type = 'file';
    file.accept = '.json';
    const status = make(box,'div');
    status.setAttribute('role','status');
    const version = document.querySelector(local ? 'header .meta' : 'main small')?.textContent.match(/^ConfigForge (\S+)$/)?.[1];
    file.onchange = async () => {
      status.replaceChildren();
      const selected = file.files[0];
      if (!selected) return;
      try {
        if (selected.size > 65536) throw Error();
        const data = JSON.parse(await selected.text());
        if (file.files[0] !== selected) return;
        if (typeof data.version !== 'string' || !data.version) throw Error();
        if (version && version !== data.version) {
          status.textContent = t('手册与清单版本不符，请使用同版下载包。','Version mismatch. Get the matching package for this manual.') + ' ' + version + ' ≠ ' + data.version;
          return;
        }
        if (data.package === 'runtime') {
          const formats = /* readers */{};
          const supported = Object.entries(formats).every(([lang,readers]) =>
            Object.entries(readers).every(([fmt,module])=>data.languages?.[lang]?.[fmt]===module));
          if (!supported || data.runtimeReaderContract !== '1.0') {
            status.textContent = t('缺少读取器声明或协议不匹配，请重新下载对应版本。','Missing readers or incompatible contract. Get the matching Runtime ZIP.');
            return;
          }
          make(status,'p','Runtime '+data.version+' · '+t('核对 config-forge --version。运行接入示例还需同版 examples。','Check config-forge --version. For the integration test also obtain matching examples.'));
          const link = make(status,'a',t('使用 Runtime 包 →','Use the Runtime package →'));
          const section = en ? 'use-the-runtime-package' : '使用-runtime-包';
          link.href = local ? '#'+(en?'en-':'')+'runtime-'+section :
            '../runtime/'+(location.protocol==='file:'?'index.html':'')+'#'+section;
          return;
        }
        if ((data.package && !['examples','game-systems'].includes(data.package)) || !Array.isArray(data.projects) ||
            !Array.isArray(data.readers) || data.cwd !== '.') throw Error();
        if (!data.projects.includes(build.split(' ')[2])) throw Error();
        const commands = reads.filter(cmd => data.readers.includes(cmd.split(' ')[1]));
        make(status,'p',t('核对 config-forge --version 应为 ','Match config-forge --version to ')+data.version);
        make(status,'pre',build);
        if (commands.length) {
          make(status,'p',t('导出成功后任选一种读取方式','After a successful export, choose one reader'));
          for (const cmd of commands) make(status,'pre',cmd);
        } else make(status,'p',t('按随包说明查看 JSON。','Check the JSON using the bundled guide.'));
      } catch {
        if (file.files[0] === selected) status.textContent = t('无法识别，请选择解压后的 examples.json 或 runtime.json。','Select examples.json or runtime.json from an extracted package.');
      }
    };
  }

  // Keep controls outside the code so manual selection and clipboard text agree.
  for (const code of document.querySelectorAll('pre > code')) {
    const pre = code.parentElement;
    const wrapper = document.createElement('div');
    wrapper.className = 'codePanel';
    const en = code.closest('article[lang=en]') || (!local && english());
    pre.replaceWith(wrapper);
    const bar = make(wrapper,'div','','codeTools');
    const lang = code.className.replace('language-','');
    make(bar,'span',({sh:'Shell',cpp:'C++',csharp:'C#',ts:'TypeScript',cfs:'ConfigForge DSL'})[lang] || lang.toUpperCase() || 'TEXT');
    if (local && /^(sh|bash)$/.test(lang) && /(?:^|\s)(?:cases\/|(?:standard|sword)\/ConfigForge\.)/m.test(code.textContent))
      make(bar,'span',en?'Examples required':'需示例包','needsPackage');
    const copyLabel = en ? 'Copy code' : '复制代码';
    const copy = make(bar,'button',copyLabel);
    copy.setAttribute('aria-live','polite');
    wrapper.append(pre);
    pre.tabIndex = 0;
    copy.onclick = async () => {
      const text = code.textContent;
      let ok = false;
      try {
        await navigator.clipboard.writeText(text);
        ok = true;
      } catch {
        const selection = getSelection();
        pre.focus({preventScroll:true});
        selection.selectAllChildren(code);
        try { ok = document.execCommand('copy'); } catch {}
        if (ok) selection.removeAllRanges();
      }
      copy.textContent = ok ? label('已复制','Copied') : label('已选中，请手动复制','Selected · copy manually');
      setTimeout(() => {copy.textContent = copyLabel;},2200);
    };
  }

  function embedded() {
    const rows = [];
    for (const article of document.querySelectorAll('main article')) {
      if (article.hidden) continue;
      const title = article.querySelector('h1').textContent;
      let record = ['#' + article.id,title,'','',false,article.dataset.page];
      rows.push(record);
      for (const el of article.children) {
        if (/^H[2-6]$/.test(el.tagName) && el.id) {
          record = ['#' + el.id,title,el.textContent,'',false,article.dataset.page];
          rows.push(record);
        } else {
          const body = el.classList.contains('codePanel') ? el.querySelector('code') : el;
          record[3] += ' ' + body.textContent.replace(/\s+/g,' ');
        }
      }
    }
    if (english()) return rows;
    for (const el of document.querySelectorAll('.lesson[id]')) {
      const insight = document.querySelector('.insight[data-for="' + el.id + '"]');
      rows.push(['#' + el.id,label('互动教程','Tutorial'),el.querySelector('h1')?.textContent || el.id,
        (el.textContent + ' ' + (insight?.textContent || '')).replace(/\s+/g,' ')]);
    }
    return rows;
  }

  // Each standalone page has one canonical URL. The manual uses article
  // routes instead of leaking a file path or a local preview address.
  const canonical = document.querySelector('link[rel=canonical]')?.href;
  if (local && canonical && location.protocol==='file:') {
    const chapters = new Map([...document.querySelectorAll('article[data-page]')].map(el=>[el.dataset.page,el]));
    for (const a of document.querySelectorAll('a[href^="https://"]')) {
      const url = new URL(a.href);
      const route = url.href.startsWith(canonical) && url.href.slice(canonical.length).split('#')[0];
      const chapter = chapters.get(route);
      const id = chapter && chapter.id + (url.hash ? '-' + decodeURIComponent(url.hash.slice(1)) : '');
      if (id && document.getElementById(id)) a.href = '#'+id;
      else if (route==='zh-CN/') {
        a.href = '#design-0';
        a.textContent = '打开本地手册 →';
      } else {
        const note = a.closest('[lang]')?.lang==='en' ? 'Online' : '需联网';
        if (!a.textContent.includes('↗')) a.dataset.online = note;
        a.title = note;
      }
    }
  }
  const peers = JSON.parse(document.getElementById('peerMap')?.textContent || '{}');
  const switcher = local ? (canonical && make(document.querySelector('header'),'a','','switchDocs')) :
    document.querySelector('header a[lang]');
  const original = switcher?.href;
  const headings = [...document.querySelectorAll('main h1,main :is(h2,h3,h4,h5,h6)[id],.lesson h1')];
  const hashId = () => {
    try { return decodeURIComponent(location.hash.slice(1)); } catch { return ''; }
  };
  const language = switcher?.textContent;
  let reading;
  function translate(current) {
    if (!switcher) return;
    reading = current;
    const section = current?.matches('h2,h3,h4,h5,h6');
    const demo = current?.closest('#try-sword,#try-quest,#try-readers')?.id;
    const equivalent = local ? peers[current?.id] : demo || current?.dataset.peer;
    const fallback = section && !equivalent;
    const caption = local ? label('English','中文') : language;
    const text = caption + (fallback ? label(' · 章首',' · Top') : '');
    if (switcher.textContent !== text) switcher.textContent = text;
    switcher.title = fallback ? label('暂无对应小节，切换到英文章首','No matching section. Open the Chinese chapter at the top.') :
      label('切换到对应的英文内容','Read this topic in Chinese');
    if (!local) {
      const next = new URL(original);
      const chapter = current?.dataset.peerPage;
      if (chapter) next.pathname = next.pathname.replace(/[^/]+\/(index\.html)?$/,chapter+'/$1');
      next.hash = equivalent || '';
      switcher.href = next.href;
      return;
    }
    const parent = current?.closest('article,.lesson');
    const target = equivalent || peers[parent?.id] || 'en-quick-start';
    switcher.href = document.body.classList.contains('landing') && location.protocol!=='file:' ?
      new URL('en/'+(demo?'#'+demo:''),canonical).href : '#' + target;
    switcher.lang = english() ? 'zh-CN' : 'en';
  }
  const shareNotice = make(document.body,'div','','shareNotice');
  shareNotice.setAttribute('role','status');
  let timeout;
  async function copyLink(url) {
    clearTimeout(timeout);
    shareNotice.replaceChildren();
    try {
      await navigator.clipboard.writeText(url.href);
      shareNotice.textContent = label('已复制在线章节链接','Online section link copied');
      timeout = setTimeout(()=>shareNotice.replaceChildren(),2400);
    } catch {
      const field = make(shareNotice,'input');
      field.readOnly = true;
      field.value = url.href;
      field.setAttribute('aria-label',label('手动复制在线链接','Copy this online link'));
      make(shareNotice,'button',label('关闭','Close')).onclick = ()=>shareNotice.replaceChildren();
      field.focus();
      field.select();
    }
  }
  for (const h of headings) {
    if (!canonical) break;
    const article = h.closest('article,.lesson');
    const section = h.tagName !== 'H1';
    const id = section ? h.id : article?.id;
    const title = h.textContent;
    if (section && ((article?.dataset.page || canonical).endsWith('/errors/') || title.startsWith('--')) && h.tagName === 'H3') {
      const anchor = document.createElement('a');
      anchor.href = '#' + h.id;
      anchor.textContent = title;
      h.replaceChildren(anchor);
    }
    const share = make(h,'button','','shareTopic');
    const caption = (article ? article.lang === 'en' : english()) ? 'Copy online link' : '复制在线链接';
    share.title = caption;
    share.setAttribute('aria-label',caption + ' · ' + title);
    share.onclick = () => {
      const url = new URL(article?.dataset.page || '',canonical);
      if (article?.classList.contains('lesson')) url.hash = id;
      else if (section) url.hash = article ? id.slice(article.id.length+1) : id;
      copyLink(url);
    };
  }
  let pending = false;
  // Limit layout reads to the visible article set, even in the single file.
  let visible;
  const refresh = () => {
    visible = headings.filter(h=>h.getClientRects().length);
  };
  window.addEventListener('hashchange',()=>{ visible = null; });

  function track() {
    if (pending || !switcher) return;
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      const selected = document.getElementById(hashId());
      const threshold = local ? 100 : 140;
      // Near the end of a chapter the browser cannot scroll the anchor to the top.
      if (selected) {
        const top = selected.getBoundingClientRect().top;
        const bottom = window.scrollY + innerHeight >= document.documentElement.scrollHeight - 1;
        if (Math.abs(top) < threshold || (bottom && top >= 0 && top < innerHeight)) return translate(selected);
      }
      if (!visible) refresh();
      let lo = 0, hi = visible.length;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (visible[mid].getBoundingClientRect().top <= threshold) lo = mid+1;
        else hi = mid;
      }
      translate(visible[lo-1] || selected);
    });
  }
  window.addEventListener('scroll',track,{passive:true});
  translate(document.getElementById(hashId()));
  // Keep the offset in this history entry only. A new visit with a deep link
  // must never inherit the scroll position of a previous visit to the file.
  if (switcher) {
    const file = local && location.protocol === 'file:';
    const key = 'configforge.reading:' + location.pathname;
    const capture = node => ({id:node.id, top:node.getBoundingClientRect().top, width:innerWidth});
    function saveState(update) {
      try { history.replaceState({...history.state,...update},''); } catch {}
    }
    function remember() {
      if (!reading?.getClientRects().length) return;
      const node = reading.id ? reading : reading.closest('article,.lesson');
      if (node?.id) saveState({position:{...capture(node),hash:location.hash}});
    }

    // Pass a position only for an explicit round trip. No referrer or scroll
    // offset goes in the URL, so a shared link always opens at the heading.
    const transferKey = 'configforge.jump:'+canonical.split(/\/(?:zh-CN|en)\//)[0];
    let transfer;
    function send(href,update) {
      transfer = {href,update,time:Date.now()};
      if (!local) try { sessionStorage.setItem(transferKey,JSON.stringify(transfer)); } catch {}
    }
    function receive() {
      let jump = transfer;
      transfer = undefined;
      if (!local) try {
        jump = JSON.parse(sessionStorage.getItem(transferKey));
        sessionStorage.removeItem(transferKey);
      } catch {}
      if (!jump || jump.href!==location.href || Date.now()-jump.time>30000) return;
      if (jump.update.origin) saveState({origin:jump.update.origin});
      if (jump.update.position) saveState({position:{...jump.update.position,hash:location.hash}});
    }
    function resume() {
      receive();
      const pos = history.state?.position;
      if (!pos || pos.hash !== location.hash || !Number.isFinite(pos.top)) return;
      const node = document.getElementById(pos.id);
      if (!node?.getClientRects().length) return;
      if (pos.width === innerWidth) window.scrollBy(0,node.getBoundingClientRect().top-pos.top);
      else node.scrollIntoView();
      translate(node);
    }
    document.addEventListener('click',e=>{
      const a = e.target.closest('a[href]');
      if (!a || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || a.target) return;
      remember();
      if (!a.hash) return;
      const origin = history.state?.origin;
      if (origin?.at===location.href && origin.href===a.href) {
        send(a.href,{position:origin.position});
        return;
      }
      const section = a.closest('p')?.previousElementSibling;
      if (!section?.matches('h2[id],h3[id]') || !a.hash.includes('cf_validation_')) return;
      const href = new URL(location.href);
      href.hash = section.id;
      send(a.href,{origin:{at:a.href,href:href.href,position:capture(section)}});
    },true);
    window.addEventListener('pagehide',()=>{
      remember();
      const pos = history.state?.position;
      if (file && pos && pos.hash === location.hash && pos.id !== 'design-0') {
        try { localStorage.setItem(key,JSON.stringify(pos)); } catch {}
      }
    });
    window.addEventListener('pageshow',()=>setTimeout(resume,0));
    window.addEventListener('hashchange',resume);
    if (file && !location.hash) {
      let saved;
      try {
        const value = localStorage.getItem(key);
        if (value) saved = value.startsWith('{') ? JSON.parse(value) : {id:value};
      } catch {}
      const last = saved && document.getElementById(saved.id);
      const heading = last?.matches('article,.lesson') ? last.querySelector('h1') : last;
      if (heading?.matches('h1,h2,h3,h4,h5,h6') && last.closest('article,.lesson')) {
        const link = make(document.getElementById('design-0'),'a','继续阅读 / Resume · '+heading.textContent,'resumeDocs');
        link.href = '#'+last.id;
        link.onclick = e=>{
          if (!e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey && Number.isFinite(saved.top))
            send(link.href,{position:saved});
        };
        document.querySelector('#design-0 h1').after(link);
      }
    }
  }
  const trigger = make(document.querySelector('header'),'button','','findDocs');
  trigger.setAttribute('aria-haspopup','dialog');
  const dialog = make(document.body,'dialog','','docFinder');
  const top = make(dialog,'div','','finderTop');
  const input = make(top,'input');
  input.type = 'search';
  const close = make(top,'button');
  close.onclick = () => dialog.close();
  const count = make(dialog,'div','','finderStatus');
  count.setAttribute('role','status');
  const results = make(dialog,'div','','finderResults');
  let rankRows, indexedLanguage, loading = false, restoreScroll = 0;
  function updateLabels() {
    trigger.textContent = label('搜索','Search');
    trigger.title = label('全文搜索','Full-text search') + ' (Ctrl / ⌘ K)';
    dialog.setAttribute('aria-label',trigger.title);
    input.placeholder = label('输入问题、命令或粘贴报错','Ask a question or paste an error');
    input.setAttribute('aria-label',input.placeholder);
    close.textContent = label('关闭','Close');
  }
  updateLabels();
  window.addEventListener('hashchange', () => {
    translate(document.getElementById(hashId()));
    if (local) updateLabels();
  });
  function search() {
    const q = input.value.trim().toLowerCase();
    const words = q.split(/[\s=]+/).filter(Boolean);
    results.replaceChildren();
    results.scrollTop = 0;
    if (!q) {
      count.textContent = label('试试这些关键词','Try a search');
      for (const term of [label('删道具影响哪些表','Which tables reference an item?'),label('空奖池为什么没报错','Why was an empty pool missed?'),'CF_DATA_INVALID_FOREIGN_KEY','--dry-run']) {
        make(results,'button',term).onclick = () => {input.value = term; search(); input.focus();};
      }
      return;
    }
    const hits = rankRows ? rankRows(q) : [];
    count.textContent = hits.length ? label(hits.length+' 处匹配',hits.length+' matches') :
      label('没有匹配结果，试试更短的关键词','No matches. Try fewer words.');
    const mark = (parent,text) => {
      const lower = text.toLowerCase();
      const term = words.find(w=>lower.includes(w));
      if (!term) { parent.textContent = text; return; }
      const i = lower.indexOf(term);
      parent.append(text.slice(0,i));
      make(parent,'mark',text.slice(i,i+term.length));
      parent.append(text.slice(i+term.length));
    };
    let shown = 0;
    function more() {
      for (const {row:[href,title,part,text]} of hits.slice(shown,shown+25)) {
        const a = make(results,'a');
        a.href = base + href;
        const url = new URL(a.href);
        if (url.protocol === 'file:' && url.pathname.endsWith('/')) {
          url.pathname += 'index.html';
          a.href = url.href;
        }
        mark(make(a,'strong'),title + (part ? ' › ' + part : ''));
        const lower = text.toLowerCase();
        const word = words.find(w=>lower.includes(w));
        const from = word ? Math.max(0,lower.indexOf(word)-45) : 0;
        mark(make(a,'span'),(from?'…':'') + text.slice(from,from+145) + (text.length>from+145?'…':''));
        a.onclick = () => {
          try {
            history.replaceState({...history.state,docSearch:{q:input.value,top:results.scrollTop}},'');
          } catch {}
          dialog.close();
          if (local && href.startsWith('#')) {
            const filter = document.getElementById('filterTitles');
            filter.value = '';
            filter.dispatchEvent(new Event('input'));
            if (location.hash === a.hash) route();
          }
        };
      }
      shown += 25;
      if (shown < hits.length) {
        const button = make(results,'button',label('更多结果','More results'));
        button.onclick = () => {button.remove(); more();};
      }
    }
    more();
    if (restoreScroll && hits.length) {
      while (shown < hits.length && results.scrollHeight < restoreScroll + results.clientHeight) {
        results.querySelector('button')?.remove();
        more();
      }
      results.scrollTop = restoreScroll;
      restoreScroll = 0;
    }
  }

  function open() {
    if (!dialog.open) dialog.showModal();
    input.focus();
    input.select();
    if (local && indexedLanguage !== document.documentElement.lang) {
      rankRows = finder(embedded(),glossary,commandFlags,recipeIds);
      indexedLanguage = document.documentElement.lang;
    }
    search();
    if (loading || local) return;
    loading = true;
    const script = make(document.head,'script');
    script.onload = () => {
      rankRows = finder(window.configForgeSearch,glossary,commandFlags,recipeIds);
      search();
    };
    script.onerror = () => {
      loading = false;
      count.textContent = label('站点索引未加载，请重试','Index unavailable. Reopen to retry.');
    };
    if (!local) count.textContent = label('正在加载索引…','Loading index…');
    script.src = base + 'search-' + document.documentElement.lang + '.js';
  }
  function restore() {
    const last = history.state?.docSearch;
    if (!last || dialog.open) return;
    input.value = last.q;
    restoreScroll = last.top;
    history.replaceState({...history.state,docSearch:null},'');
    open();
  }
  window.addEventListener('popstate',()=>setTimeout(restore,0));
  window.addEventListener('pageshow',event=>{
    if (event.persisted || performance.getEntriesByType('navigation')[0]?.type==='back_forward') restore();
  });
  trigger.onclick = open;
  input.oninput = search;
  input.onkeydown = e => {
    const hit = results.querySelector('a');
    if (e.isComposing) return;
    if (e.key === 'Enter') hit?.click();
    if (e.key === 'ArrowDown' && hit) { e.preventDefault(); hit.focus(); }
  };
  results.onkeydown = e => {
    if (e.isComposing || !['ArrowDown','ArrowUp'].includes(e.key)) return;
    const next = e.key==='ArrowDown' ? e.target.nextElementSibling : e.target.previousElementSibling || input;
    if (next) { e.preventDefault(); next.focus(); }
  };
  window.addEventListener('keydown',e => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {e.preventDefault(); open();}
  });
})();
