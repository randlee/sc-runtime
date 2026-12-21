export interface Host {
  openExternal(url: string): Promise<void>;
}
