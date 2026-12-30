import { readFileSync } from 'node:fs';

const read = path => JSON.parse(readFileSync(new URL('../../'+path,import.meta.url),'utf8'));
const archive = 'tools/docs/benchmark.json';
const bench = read(archive);
const paired = read(bench.paired);
const count = n => n.toLocaleString('en-US');
const size = bytes => (bytes/2**20).toFixed(1)+' MiB';
const ms = n => n.toFixed(2)+' ms';
const sorted = values => {
  if (!values.length || values.some(value=>!Number.isFinite(value) || value<=0)) throw Error('Invalid measurement');
  return values.sort((a,b)=>a-b);
};
const median = values => (values[values.length/2-1]+values[values.length/2])/2;

export function measurements(en) {
  const t = (zh,us) => en ? us : zh;
  const jobs = bench.books[0].jobs;
  const parallel = jobs+t(' 线程',' workers');
  const machine = [bench.cpu,bench.platform,bench.revision].join(' · ');
  const setup = machine+' · '+parallel;
  const headers = t(['Excel 行数','构建','中位数','P90','峰值 RSS','行/秒','产物大小'],
    ['Excel rows','Build','Median','P90','Peak RSS','Rows/s','Output']);
  const rows = [];
  const comparison = {
    headers:t(['Excel 工作表','首次导出','无改动重建'],['Excel worksheet','First export','Unchanged rebuild']),
    caption:t('一次生成 JSON、二进制和 MessagePack。每项取 10 次运行的中位数。',
      'One run writes JSON, binary and MessagePack. Each time is the median of 10 runs.'),
    workloads:[]
  };
  const commands = [];
  const col = name => bench.columns.indexOf(name);
  for (const book of bench.books) {
    if (book.jobs!==jobs || book.binary_sha256!==bench.books[0].binary_sha256 || !book.artifacts_sha256)
      throw Error('Inconsistent workbook provenance');
    commands.push(`python3 tools/benchmark_projects.py --${book.case} --rows ${book.rows} --jobs ${jobs} --repeat 6 --rebuild --baseline-binary target/release/config-forge`);
    const kind = book.case==='xlsx' ? t('整数','integers') : t('混合','mixed');
    const label = t(`${count(book.rows)} 行 × ${book.width} 列 · ${kind}`,
      `${count(book.rows)} rows × ${book.width} columns · ${kind}`);
    const timesMs = [];
    for (const phase of ['new','rebuild']) {
      const samples = book.samples.filter(row=>row[col('phase')]===phase && row[col('sample')]!==0);
      if (samples.length!==10 || new Set(samples.map(r=>r.slice(0,2).join())).size!==10)
        throw Error('Incomplete Excel samples');
      const times = sorted(samples.map(row=>row[col('seconds')]*1000));
      const rss = sorted(samples.map(row=>row[col('peak_rss_bytes')]));
      const time = median(times);
      timesMs.push(time);
      rows.push([count(book.rows)+' · '+kind, phase==='new'?t('首次导出','First export'):t('无改动重建','Unchanged'),
        ms(time),ms(times[Math.ceil(times.length*.9)-1]),size(median(rss)),phase==='new'?count(Math.round(book.rows*1000/time)):'—',size(book.artifact_bytes)]);
    }
    comparison.workloads.push({label,timesMs});
  }
  const rowCount = bench.books[0].rows, excelTime = rows[0][2];
  const intro = t(
    `${parallel}将 ${count(rowCount)} 行整数 Excel 表首次导出为 JSON、二进制和 MessagePack，中位数 ${excelTime}。输入不变时再次构建为 ${rows[1][2]}。`,
    `With ${parallel}, the first export of ${count(rowCount)} Excel rows of integers to JSON, binary and MessagePack took a median of ${excelTime}. Rebuilding unchanged inputs took ${rows[1][2]}.`);
  const method = t('单张 XLSX，每行 10 列。混合表含中文、布尔值、小数与公式缓存。每组预热两次后计 10 次独立 Release CLI 运行，含启动与写盘。表中峰值内存取中位数。',
    'One XLSX sheet with 10 columns. Mixed rows include Chinese text, booleans, decimals and cached formula results. Each phase includes 10 Release CLI runs after two warm-ups, including startup and writes. Peak RSS is a median.');
  const game = {
    title:t('真实游戏工程 · 首次、重建与改字段','Game project · First build, rebuild and single-field edit'),
    headers:t(['平台','操作','中位数','P90','峰值内存'],['Platform','Action','Median','P90','Peak memory']),
    rows:[]
  };
  const phases = {new:t('首次构建','First build'),rebuild:t('无改动重建','Unchanged'),updated:t('改一个字段','One field edited')};
  const samples = new Set();
  for (const [key,label] of [['macos-arm64-apfs','macOS ARM64'],['parallels-arm64-ntfs','Windows ARM64 VM']]) {
    const platform = paired.platforms[key];
    for (const [phase,name] of Object.entries(phases)) {
      const r = platform.metrics[phase];
      sorted([r.median_ms,r.p90_ms,r.median_peak_bytes,r.samples]);
      samples.add(r.samples);
      game.rows.push([label,name,ms(r.median_ms),ms(r.p90_ms),size(r.median_peak_bytes)]);
    }
  }
  if (samples.size!==1) throw Error('Different project sample counts');
  game.note = `${paired.input} · CLI ${paired.candidate} · ` + t(
    `每种操作 ${[...samples][0]} 次，${paired.jobs} 线程。Windows 11 在 Parallels 中运行。重建跨秒并重启 CLI。平台环境不同，仅在同一平台内比较。`,
    `${[...samples][0]} runs per action, ${paired.jobs} workers. Windows 11 ran in Parallels. Rebuilds restarted the CLI in a later second. Compare within each platform only.`);
  const micro = {
    title:t('Criterion 微基准 · 解析、校验与编码','Criterion microbenchmarks · Parsing, validation and encoding'),
    headers:t(['用例','每轮输入','平均耗时'],['Case','Input per iteration','Mean time']),
    note:machine+' · '+t('每例 30 个样本，各样本按迭代次数折算后取均值。编码使用内存计数流。各组输入不同，不能相加推算 CLI 时间。',
      'Mean of 30 per-sample times normalized by iteration count. Encoding uses a counting sink. Inputs differ across groups. These times do not add up to CLI latency.'),
    rows:Object.entries(bench.criterion).map(([name,{times,iters}])=>{
      if (times.length!==30 || iters.length!==30) throw Error('Incomplete Criterion samples for '+name);
      const ns = sorted(times.map((time,i)=>time/iters[i])).reduce((a,b)=>a+b,0)/times.length;
      const [suite,id] = name.split('/');
      const input = {parsing:'2,048',normalized:id==='scalar'?'2,048':'512',
        rules:['dense_fk','sparse_fk','combined'].includes(id)?'4 × 16,384':'16,384',encoding:'8,192'}[suite];
      if (!input) throw Error('Unknown Criterion workload '+name);
      return [name,id==='sha256_1mib'?'1 MiB':input+t(' 行',' rows'),ns>=1e6?ms(ns/1e6):(ns/1000).toFixed(2)+' µs'];
    })
  };
  return {headers,rows,comparison,intro,method,setup,archive,paired:bench.paired,game,micro,commands,
    sampleLabel:t('采样记录','Samples'),rowCount,excelTime,parallel};
}

export function benchmarkMarkdown({comparison,setup}) {
  return [
    comparison.caption, '',
    '| '+comparison.headers.join(' | ')+' |',
    '| --- | ---: | ---: |',
    ...comparison.workloads.map(({label,timesMs})=>'| '+label+' | '+timesMs.map(n=>'**'+ms(n)+'**').join(' | ')+' |'),
    '', '<sub>'+setup+'</sub>'
  ].join('\n');
}
