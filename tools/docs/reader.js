(() => {
  const en = document.documentElement.lang === 'en';
  const local = document.querySelector('#contents');
  const base = local ? '' : document.currentScript.dataset.base;
  const label = (zh,english) => en ? english : zh;
  const make = (parent,tag,text,cls) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    parent.append(node);
    return node;
  };

  // Keep controls outside the code so manual selection and clipboard text agree.
  for (const code of document.querySelectorAll('pre > code')) {
    const pre = code.parentElement;
    const wrapper = document.createElement('div');
    wrapper.className = 'codePanel';
    pre.replaceWith(wrapper);
    const bar = make(wrapper,'div','','codeTools');
    const lang = code.className.replace('language-','');
    make(bar,'span',({sh:'Shell',cpp:'C++',csharp:'C#',ts:'TypeScript',cfs:'ConfigForge DSL'})[lang] || lang.toUpperCase() || 'TEXT');
    const copy = make(bar,'button',label('复制代码','Copy code'));
    copy.setAttribute('aria-live','polite');
    wrapper.append(pre);
    copy.onclick = async () => {
      const text = code.textContent;
      let ok = false;
      try {
        await navigator.clipboard.writeText(text);
        ok = true;
      } catch {
        const selection = getSelection();
        selection.selectAllChildren(code);
        try { ok = document.execCommand('copy'); } catch {}
        if (ok) selection.removeAllRanges();
      }
      copy.textContent = ok ? label('已复制','Copied') : label('已选中，请手动复制','Selected · copy manually');
      setTimeout(() => {copy.textContent = label('复制代码','Copy code');},2200);
    };
  }

  function embedded() {
    const rows = [];
    for (const article of document.querySelectorAll('main article')) {
      const title = article.querySelector('h1').textContent;
      let record = ['#' + article.id,title,'',''];
      rows.push(record);
      for (const el of article.children) {
        if (/^H[2-6]$/.test(el.tagName) && el.id) {
          record = ['#' + el.id,title,el.textContent,''];
          rows.push(record);
        } else {
          const body = el.classList.contains('codePanel') ? el.querySelector('code') : el;
          record[3] += ' ' + body.textContent.replace(/\s+/g,' ');
        }
      }
    }
    for (const el of document.querySelectorAll('.lesson[id]')) {
      const insight = document.querySelector('.insight[data-for="' + el.id + '"]');
      rows.push(['#' + el.id,label('互动教程','Tutorial'),el.querySelector('h1')?.textContent || el.id,
        (el.textContent + ' ' + (insight?.textContent || '')).replace(/\s+/g,' ')]);
    }
    return rows;
  }

  // Use ordinary fragment links so a specific diagnostic can be bookmarked.
  for (const h of document.querySelectorAll('#error-codes h3, main h3[id]')) {
    if (!/^(CF_|field\.|index\.|validator\.|asset\.|foreign_key\.)/.test(h.textContent)) continue;
    const anchor = document.createElement('a');
    anchor.href = '#' + h.id;
    anchor.textContent = h.textContent;
    h.replaceChildren(anchor);
  }
  const trigger = make(document.querySelector('header'),'button',label('搜索','Search'),'findDocs');
  trigger.title = label('全文搜索','Full-text search') + ' (Ctrl / ⌘ K)';
  trigger.setAttribute('aria-haspopup','dialog');
  const dialog = make(document.body,'dialog','','docFinder');
  dialog.setAttribute('aria-label',trigger.title);
  const top = make(dialog,'div','','finderTop');
  const input = make(top,'input');
  input.type = 'search';
  input.placeholder = label('搜索正文、错误码、命令和代码','Search guides, errors, commands and code');
  input.setAttribute('aria-label', input.placeholder);
  const close = make(top,'button',label('关闭','Close'));
  close.onclick = () => dialog.close();
  const count = make(dialog,'div','','finderStatus');
  count.setAttribute('role','status');
  const results = make(dialog,'div','','finderResults');
  let rows, loading = false;
  function search() {
    const q = input.value.trim().toLowerCase();
    const words = q.split(/\s+/);
    results.replaceChildren();
    results.scrollTop = 0;
    if (!q) {
      count.textContent = label('试试这些关键词','Try a search');
      for (const term of ['@range','CF_DATA_INVALID_FOREIGN_KEY','--dry-run','floor_by_class_exp']) {
        make(results,'button',term).onclick = () => {input.value = term; search(); input.focus();};
      }
      return;
    }
    const hits = [];
    for (const row of rows) {
      const [,title,part,text] = row;
      const heading = (title + ' ' + part).toLowerCase();
      const body = text.toLowerCase();
      if (!words.every(w=>heading.includes(w) || body.includes(w))) continue;
      const rank = part.toLowerCase() === q ? 0 : heading.includes(q) ? 1 : body.includes(q) ? 2 : 3;
      hits.push({row,rank});
    }
    hits.sort((a,b)=>a.rank-b.rank);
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
  }

  function open() {
    if (!dialog.open) dialog.showModal();
    input.focus();
    input.select();
    if (!rows) rows = local ? embedded() : [];
    search();
    if (loading || (local && (location.protocol === 'file:' || !document.body.dataset.start))) return;
    loading = true;
    const script = make(document.head,'script');
    script.onload = () => {
      rows = window.configForgeSearch;
      if (local) rows = [...embedded(), ...rows.filter(row=>row[4])];
      search();
    };
    script.onerror = () => {
      loading = false;
      count.textContent = label('站点索引未加载，请重试','Index unavailable. Reopen to retry.');
    };
    if (!local) count.textContent = label('正在加载索引…','Loading index…');
    script.src = base + 'search-' + document.documentElement.lang + '.js';
  }
  trigger.onclick = open;
  input.oninput = search;
  input.onkeydown = e => {
    const hit = results.querySelector('a');
    if (e.isComposing) return;
    if (e.key === 'Enter') hit?.click();
    if (e.key === 'ArrowDown' && hit) { e.preventDefault(); hit.focus(); }
  };
  window.addEventListener('keydown',e => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {e.preventDefault(); open();}
  });
})();
