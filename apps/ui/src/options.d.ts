declare module 'virtual:options' {
  /** more：收在哪个折叠里 */
  export interface Option { page: string; name: string; say?: string; tab?: string; more?: string }
  const list: Option[];
  export default list;
}
