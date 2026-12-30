// Repository readers can always reach CI. Renderers resolve the same links
// to a local preview ZIP or a versioned release via edition.py and render-public.
export const repo = 'https://github.com/watsonsong/ConfigForge';
export const ci = repo+'/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+status%3Asuccess';
export const examples = 'https://watsonsong.github.io/ConfigForge/game-systems.zip';

export function manualDownloads(source) {
  return source.replaceAll('[同一构建]('+ci+')','[同一构建]('+repo+'/releases/latest)').replaceAll('[获取入门与运行时示例]('+ci+')','[获取入门与运行时示例]('+examples+')')
    .replaceAll('[完整示例包]('+ci+')','[完整示例包]('+repo+'/releases/latest)');
}
