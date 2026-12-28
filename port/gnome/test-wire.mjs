import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
// Load the same ESM that GNOME uses, without repo-wide package.json changes.
const src=await fs.readFile(new URL('./voideye@oulmat.github.io/wire.js',import.meta.url));
const {request,response}=await import('data:text/javascript;base64,'+src.toString('base64'));
assert.equal(Buffer.from(request(1920,1080,null,false,false)).toString('hex'),'5645513180073804ffffffff00000000');
assert.equal(Buffer.from(request(1920,1080,[1919,1079],true,true)).toString('hex'),'56455131800738047f07370403000000');
const good=Buffer.from('564552310003b0010040140032000000','hex');
assert.deepEqual(response(good),{w:768,h:432,bytes:1327104,delay:50,paused:false});
assert.equal(response(Buffer.from('564552310000000000000000f4010100','hex')).paused,true);
for(const index of [0,5,7,9,13,14,15]){let bad=Buffer.from(good);bad[index]=255;assert.throws(()=>response(bad));}
for(const [w,h,pt] of [[0,1,null],[1,1,[1,0]],[1,1,[0,1]],[1,1,[-1,0]],[16385,1,null],[3.5,2,null]])assert.throws(()=>request(w,h,pt,true,false));
console.log('PASS: fixed wire encoding, bounded size, rejected pointers, lengths, delays and unknown state');
