const TRANSIENT_MARKET_FAILURE =
  /\b(403|408|425|429|500|502|503|504)\b|timed? out|timeout|temporarily|rate.?limit|network|dns|fetch failed|connection reset|unexpected eof|连接|暂时|繁忙|限流/i;

export function isTransientMarketFailure(message: string): boolean {
  return TRANSIENT_MARKET_FAILURE.test(message);
}
