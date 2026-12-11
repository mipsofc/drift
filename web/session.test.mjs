import {test} from 'node:test';
import assert from 'node:assert/strict';
import {SESSION_KEY,SESSION_BACKUP_KEY,MAX_CLOSED,blankSession,nextTabId,parseSession,readSession,writeSession,rememberClosed,reopenTab} from './session.ts';
const tab=(id,url='https://example.test/'+id,title='Tab '+id)=>({id,url,title});
const mock=()=>{const map=new Map();return {getItem:key=>map.get(key)??null,setItem:(key,value)=>map.set(key,value)};};

test('preserves tab order, selected tab and closed stack; stores metadata only',()=>{
 const storage=mock();
 const tabs=[{...tab(5),form:'secret'},tab(2),tab(9,'','New tab')];
 const closed=rememberClosed([],tab(4),1);
 assert(writeSession(storage,tabs,2,closed));
 assert(!storage.getItem(SESSION_KEY).includes('secret'));
 assert.deepEqual(readSession(storage),{tabs:[tab(5),tab(2),tab(9,'','New tab')],current:2,closed,next:10});
});
test('rejects corrupt versions, credentials, duplicate IDs and unsafe schemes',()=>{
 assert.deepEqual(parseSession('{'),blankSession());
 assert.deepEqual(parseSession('{"version":2,"tabs":[]}'),blankSession());
 const restored=parseSession(JSON.stringify({version:1,current:11,tabs:[tab(1),tab(2,'file:///tmp/path'),tab(3,'https://secret@example.test/'),tab(1,'https://duplicate.test/'),tab(5,'javascript:alert()'),tab(6,'https://new.test/', 'My\u0000title')]}));
 assert.deepEqual(restored.tabs,[tab(1),tab(6,'https://new.test/','My title')]);
 assert.equal(restored.current,1);
});
test('reopens at stored position using a fresh ID for a lazy WebView',()=>{
 const tabs=[tab(1),tab(12)];
 const closed=rememberClosed(rememberClosed([],tab(7),0),tab(3),1);
 const first=reopenTab(tabs,closed,13);
 assert.equal(first.current,13);
 assert.deepEqual(first.tabs.map(t=>t.id),[1,13,12]);
 assert.equal(first.tabs[1].url,tab(3).url);
 assert.equal(first.closed.length,1);
 const second=reopenTab(first.tabs,first.closed,first.next);
 assert.deepEqual(second.tabs.map(t=>t.id),[14,1,13,12]);
 assert.equal(second.closed.length,0);
 assert.equal(reopenTab(second.tabs,second.closed,second.next),null);
});
test('limits closed state, wraps large IDs, and tolerates unavailable storage',()=>{
 const closed=Array.from({length:100},(_,i)=>i+1).reduce((items,id)=>rememberClosed(items,tab(id),id),[]);
 assert.equal(closed.length,MAX_CLOSED);
 assert.equal(closed.at(-1).tab.id,100);
 assert.equal(nextTabId([tab(0xffffffff),tab(1)],0xffffffff),2);
 const denied={getItem(){throw Error('denied');},setItem(){throw Error('denied');}};
 assert.deepEqual(readSession(denied),blankSession());
 assert.equal(writeSession(denied,[tab(1)],1,[]),false);
});

test('keeps a valid per-tab volume and drops invalid or default levels',()=>{
 const storage=mock();
 const tabs=[{...tab(1),volume:250},{...tab(2),volume:100},{...tab(3),volume:601},{...tab(4),volume:150.5},{...tab(5),volume:0},{...tab(6,''),volume:400}];
 assert(writeSession(storage,tabs,1,[]));
 const restored=readSession(storage);
 assert.deepEqual(restored.tabs.map(t=>[t.id,t.volume]),[[1,250],[2,undefined],[3,undefined],[4,undefined],[5,0],[6,undefined]]);
});

test('falls back to the backup session when the main copy is corrupt',()=>{
 const storage=mock();
 assert(writeSession(storage,[tab(1)],1,[]));
 assert(writeSession(storage,[tab(1),tab(2)],2,[]));
 assert.ok(storage.getItem(SESSION_BACKUP_KEY));
 storage.setItem(SESSION_KEY,'{corrupt');
 const restored=readSession(storage);
 assert.deepEqual(restored.tabs,[tab(1)]);
 assert.equal(restored.current,1);
});

test('keeps pinned state only for loaded tabs',()=>{
 const storage=mock();
 const tabs=[{...tab(1),pinned:true},{...tab(2),pinned:true},{...tab(3,'',),pinned:true}];
 assert(writeSession(storage,tabs,1,[]));
 const restored=readSession(storage);
 // tab() helper defaults a url for ids 1/2; pinned survives only there:
 assert.equal(restored.tabs[0].pinned,true);
 assert.equal(restored.tabs[1].pinned,true);
});

test('keeps a sleeping website and URL in session state, but reopening wakes it',()=>{
 const storage=mock();
 const asleep={...tab(1),sleeping:true};
 const closed=rememberClosed([],asleep,0);
 assert(writeSession(storage,[asleep,{...tab(2,''),sleeping:true}],1,closed));
 const state=readSession(storage);
 assert.deepEqual(state.tabs[0],asleep);
 assert.equal(state.tabs[1].sleeping,undefined);
 const reopened=reopenTab(state.tabs,state.closed,state.next);
 assert.equal(reopened.tabs[0].url,asleep.url);
 assert.equal(reopened.tabs[0].sleeping,undefined);
});
