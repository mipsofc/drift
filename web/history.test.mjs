import {test} from 'node:test';
import assert from 'node:assert/strict';
import {addVisit,canonicalHistoryUrl,filterHistoryEntries,groupHistoryEntries,readHistory,removeHistoryEntry,renameVisit,updateHistoryTitle} from './history.ts';

const entry=(url,title,visitedAt)=>({url,title,visitedAt});
const storageWith=rows=>{const map=new Map([['drift-history-v1',JSON.stringify(rows)]]);return {getItem:key=>map.get(key)??null};};
const valid=url=>{try{const u=new URL(url);return /^https?:$/.test(u.protocol)&&!!u.hostname;}catch{return false;}};

test('canonicalizes URLs so equivalent addresses compare equal',()=>{
  assert.equal(canonicalHistoryUrl('https://example.com'),canonicalHistoryUrl('https://example.com/'));
  assert.equal(canonicalHistoryUrl('https://EXAMPLE.com/Path'),canonicalHistoryUrl('https://example.com/Path'));
});

test('addVisit updates an existing entry instead of duplicating it',()=>{
  const entries=[entry('https://example.com/','Example',100),entry('https://other.test/','Other',50)];
  const updated=addVisit(entries,entry('https://example.com','',200));
  assert.equal(updated.length,2);
  assert.deepEqual(updated[0],entry('https://example.com/','Example',200));
  assert.equal(updated[1].url,'https://other.test/');
});

test('readHistory collapses stored duplicates that canonicalize to the same URL',()=>{
  const entries=readHistory(storageWith([
    entry('https://example.com/','Newest',200),
    entry('https://example.com','Oldest',100),
    entry('https://other.test/','Other',50),
  ]),valid);
  assert.deepEqual(entries.map(e=>e.title),['Newest','Other']);
});

test('updateHistoryTitle preserves visitedAt and order, and ignores unknown pages',()=>{
  const entries=[entry('https://a.test/','A',200),entry('https://example.com','example.com',100)];
  const updated=updateHistoryTitle(entries,'https://example.com/','Real title');
  assert.deepEqual(updated.map(e=>[e.title,e.visitedAt]),[['A',200],['Real title',100]]);
  assert.equal(updateHistoryTitle(entries,'https://missing.test/','Nope'),entries);
  assert.equal(updateHistoryTitle(entries,'https://a.test/',''),entries);
});

test('renameVisit turns a redirect into an update of the requested page entry',()=>{
  const entries=[entry('http://example.com','example.com',100),entry('https://example.com/','Older visit',10)];
  const renamed=renameVisit(entries,'http://example.com',entry('https://example.com/','Example',999));
  assert.equal(renamed.length,1);
  assert.deepEqual(renamed[0],entry('https://example.com/','Example',100));
  // A deleted entry is not resurrected by a late redirect/title report.
  const without=removeHistoryEntry(entries,'http://example.com');
  assert.equal(renameVisit(without,'http://example.com',entry('https://example.com/','Example',999)),without);
});

test('removeHistoryEntry deletes only the matching page',()=>{
  const entries=[entry('https://a.test/','A',1),entry('https://b.test','B',2)];
  assert.deepEqual(removeHistoryEntry(entries,'https://b.test/').map(e=>e.title),['A']);
});

test('filterHistoryEntries matches title or address, case-insensitively',()=>{
  const entries=[entry('https://example.com/docs','Getting started',3),entry('https://other.test/','Cooking',2)];
  assert.deepEqual(filterHistoryEntries(entries,'START').map(e=>e.title),['Getting started']);
  assert.deepEqual(filterHistoryEntries(entries,'other.test').map(e=>e.title),['Cooking']);
  assert.deepEqual(filterHistoryEntries(entries,'  '),entries);
  assert.deepEqual(filterHistoryEntries(entries,'nomatch'),[]);
});

test('groupHistoryEntries buckets into Today, Yesterday, then full dates',()=>{
  const now=new Date(2026,11,11,12).getTime();
  const entries=[
    entry('https://old.test/','Old',new Date(2026,11,8,9).getTime()),
    entry('https://yesterday.test/','Yesterday visit',new Date(2026,11,10,9).getTime()),
    entry('https://today.test/','Today visit',new Date(2026,11,11,9,5).getTime()),
    entry('https://today-later.test/','Later today',new Date(2026,11,11,11).getTime()),
  ];
  const groups=groupHistoryEntries(entries,now);
  assert.deepEqual(groups.map(g=>g.label).slice(0,2),['Today','Yesterday']);
  assert.equal(groups.length,3);
  assert.ok(groups[2].label.includes('2026')&&groups[2].label.includes('8'));
  assert.deepEqual(groups[0].entries.map(e=>e.title),['Later today','Today visit']);
});
