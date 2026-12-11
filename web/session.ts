export type SessionTab = {id:number;url:string;title:string;sleeping?:true;muted?:true;volume?:number;pinned?:true};
export type ClosedTab = {tab:SessionTab;index:number};
export type BrowserSession = {tabs:SessionTab[];current:number;closed:ClosedTab[];next:number};
export type SessionStorage = Pick<Storage,'getItem'|'setItem'>;
export const SESSION_KEY = 'drift-session-v1';
export const MAX_CLOSED = 24;
const MAX_TABS = 512;
const MAX_URL = 8192;
const MAX_TITLE = 512;
const MAX_ID = 0xffffffff;

export function blankSession():BrowserSession {
  return {tabs:[{id:1,url:'',title:'New tab'}],current:1,closed:[],next:2};
}
function row(value:unknown):Record<string,unknown>|null {
  return value !== null && typeof value === 'object' && !Array.isArray(value) ? value as Record<string,unknown> : null;
}
function number(value:unknown,min:number,max:number):number|null {
  return typeof value==='number' && Number.isInteger(value) && value>=min && value<=max ? value : null;
}
function clean(value:unknown):SessionTab|null {
  const o=row(value);if(!o)return null;
  const id=number(o.id,1,MAX_ID);
  if(id===null || typeof o.url!=='string' || o.url.length>MAX_URL) return null;
  const url=o.url;
  let title='';
  if(url){
    try{
      const dest=new URL(url);
      if(!['http:','https:'].includes(dest.protocol)||!dest.hostname||dest.username||dest.password)return null;
      title=dest.hostname;
    }catch{return null}
  }
  if(typeof o.title==='string'){
    const t=o.title.slice(0,MAX_TITLE).replace(/[\x00-\x1f\x7f]/g,' ').trim();
    if(t)title=t;
  }
  const volume=typeof o.volume==='number'&&Number.isInteger(o.volume)&&o.volume>=0&&o.volume<=600&&o.volume!==100?o.volume:undefined;
  return {id,url,title:title||'New tab',
    ...(url&&o.sleeping===true?{sleeping:true as const}:{}),
    ...(url&&o.muted===true?{muted:true as const}:{}),
    ...(url&&o.pinned===true?{pinned:true as const}:{}),
    ...(url&&volume!==undefined?{volume}:{})};
}
export function nextTabId(tabs:SessionTab[], candidate=1):number {
  let next=number(candidate,1,MAX_ID)??1;
  const occupied=new Set(tabs.map(t=>t.id));
  while(occupied.has(next))next=next===MAX_ID?1:next+1;
  return next;
}
export function parseSession(raw:string|null):BrowserSession {
  return parseValue(raw) ?? blankSession();
}
function parseValue(raw:string|null):BrowserSession|null {
  if(!raw||raw.length>10_000_000)return null;
  try {
    const data=row(JSON.parse(raw));if(!data||data.version!==1)return null;
    const tabs:SessionTab[]=[], seen=new Set<number>();
    for(const item of (Array.isArray(data.tabs)?data.tabs:[]).slice(0,MAX_TABS)){
      const tab=clean(item);
      if(tab&&!seen.has(tab.id)){tabs.push(tab);seen.add(tab.id);}
    }
    if(!tabs.length)return null;
    const current=number(data.current,1,MAX_ID);
    const closed:ClosedTab[]=[];
    for(const item of (Array.isArray(data.closed)?data.closed:[]).slice(-MAX_CLOSED)){
      const value=row(item), tab=clean(value?.tab), index=number(value?.index,0,MAX_TABS);
      if(tab && index!==null)closed.push({tab,index});
    }
    const max=Math.max(...tabs.map(t=>t.id));
    return {tabs,current:current!==null&&seen.has(current)?current:tabs[0].id,closed,next:nextTabId(tabs,max===MAX_ID?1:max+1)};
  } catch {return null;}
}
export const SESSION_BACKUP_KEY = 'drift-session-backup-v1';
export function readSession(storage:SessionStorage):BrowserSession {
  try{
    return parseValue(storage.getItem(SESSION_KEY))
      ?? parseValue(storage.getItem(SESSION_BACKUP_KEY))
      ?? blankSession();
  }catch{return blankSession();}
}
export function writeSession(storage:SessionStorage,tabs:SessionTab[],current:number,closed:ClosedTab[]):boolean {
  try {
    const selected=tabs.find(t=>t.id===current);
    const take=tabs.slice(0,MAX_TABS);
    if(selected&&!take.includes(selected))take[MAX_TABS-1]=selected;
    const previous=storage.getItem(SESSION_KEY);
    if(previous)storage.setItem(SESSION_BACKUP_KEY,previous);
    storage.setItem(SESSION_KEY,JSON.stringify({
      version:1,current,tabs:take.map(clean).filter(Boolean),
      closed:closed.slice(-MAX_CLOSED).flatMap(item=>{const tab=clean(item.tab);return tab?[{tab,index:Math.min(MAX_TABS,Math.max(0,item.index))}]:[]})
    }));
    return true;
  } catch {return false;}
}
export function rememberClosed(closed:ClosedTab[],tab:SessionTab,index:number):ClosedTab[] {
  const saved=clean(tab);
  return saved?[...closed.slice(1-MAX_CLOSED),{tab:saved,index}]:closed;
}
export function reopenTab(tabs:SessionTab[],closed:ClosedTab[],next:number):BrowserSession|null {
  const previous=closed.at(-1);if(!previous)return null;
  const id=nextTabId(tabs,next);
  const revived={...previous.tab,id,sleeping:undefined};
  const at=Math.min(previous.index,tabs.length);
  const restored=[...tabs.slice(0,at),revived,...tabs.slice(at)];
  return {tabs:restored,current:id,closed:closed.slice(0,-1),next:nextTabId(restored,id===MAX_ID?1:id+1)};
}
