"""Finite C156 F03 raw-ABI fixture. Definitions/import perform no native work."""
from __future__ import annotations
import argparse
import hashlib
import json
from pathlib import Path
import struct

LEFT, RIGHT, POISON = 0x13579BDF, 0x2468ACE0, 0xA5A5A5A5
HEADER = struct.Struct('<8s4I')
INPUT_WORDS, OUTPUT_WORDS, MAX_CASES = 270, 533, 128
ARRAYS = (('state0', 15), ('state1', 15), ('audio', 66), ('events', 146), ('query', 14))
FIELDS = ('id', 'op', 'reset_state', 'state_mode', 'buffer_mode', 'event_mode',
          'arg0', 'arg1', 'arg2', 'event_count', 'caller_mxcsr', 'reserved0', 'reserved1', 'instance')
ONE, TWO, THREE, SEVEN = 0x3F800000, 0x40000000, 0x40400000, 0x40E00000
CONTROLS = ((ONE,0,ONE),(ONE,ONE,0),(ONE,ONE,ONE),(TWO,ONE,ONE),(TWO,ONE,ONE),
            (TWO,TWO,0),(TWO,TWO,ONE),(THREE,THREE,0),(THREE,THREE,ONE),(SEVEN,ONE,ONE),(SEVEN,SEVEN,ONE))

def need(value, reason):
    if not value:
        raise ValueError('C156 fixture: ' + reason)

def arrays(events=()):
    value = {name: [LEFT] + [POISON] * (size-2) + [RIGHT] for name,size in ARRAYS}
    need(len(events) <= 48, 'physical event extent')
    for i,event in enumerate(events):
        need(len(event) == 3, 'event triple')
        value['events'][1+3*i:4+3*i] = event
    return value

def construct():
    rows, labels = [], []
    def add(label, op, bank=0, reset=0, events=(), **changes):
        row = dict.fromkeys(FIELDS, 0)
        row.update(id=len(rows)+1, op=op, instance=bank, reset_state=reset,
                   caller_mxcsr=(0x1F80,0x1FA5,0x7F80,0x9FC0)[len(rows)%4], event_count=len(events))
        row.update(changes)
        rows.append((row, arrays(events))); labels.append(label)
    def prepare(label, bank=0, reset=0):
        add(label,1,bank,reset,arg0=52,arg1=11,arg2=0x473B8000)
    add('query',0,reset=1,arg0=48)
    add('completion-info',7,arg0=24)
    add('events-query',8,arg0=20)
    for name,chunks in [('single',[1]*11),('whole',[11]),('mixed',[2,3,1,5])]:
        for bank in range(2): prepare(name+'-prepare-'+str(bank),bank,1)
        at=0
        for length in chunks:
            events=[]
            for i in range(length):
                if at+i==7:events.append((i,2,ONE))
                events.extend((i,p,w) for p,w in enumerate(CONTROLS[at+i]))
            if at==0: events.insert(0,(0,0,SEVEN))
            for bank in range(2):
                add(f'{name}-{bank}-frames-{at}-{at+length-1}',9,bank,events=events,arg0=length)
            at+=length
        for bank in range(2): add(name+'-zero-'+str(bank),9,bank,arg0=0)
    prepare('stale-prepare')
    for index,word in enumerate((TWO,TWO,ONE)): add('setter-initial-'+str(index),3,arg1=index,arg2=word)
    add('ordinary-finished-two',4,arg0=1)
    for index,word in enumerate((THREE,THREE,0)): add('setter-retrigger-'+str(index),3,arg1=index,arg2=word)
    add('zero-cannot-retire-three',4,arg0=0)
    add('stale-two-cannot-retire-three',4,arg0=1)
    add('confirm-valid-index-two',3,arg1=2,arg2=ONE)
    add('next-positive-confirms-three',4,arg0=1)
    add('mismatch-on',3,arg1=0,arg2=SEVEN)
    add('mismatch-off',3,arg1=1,arg2=ONE)
    add('mismatched-off-held',4,arg0=1)
    add('reset-preserves-all-three-parameters',2)
    add('positive-after-reset',4,arg0=1)
    prepare('reprepare-clears-state-controls-report')
    add('zero-after-reprepare',9,arg0=0)
    add('positive-after-reprepare',4,arg0=1)
    for bank,values in [(0,(ONE,ONE,ONE)),(1,(TWO,0,ONE))]:
        prepare('divergent-prepare-'+str(bank),bank)
        for index,word in enumerate(values):add(f'divergent-set-{bank}-{index}',3,bank,arg1=index,arg2=word)
    for bank in range(2):add('divergent-ordinary-'+str(bank),4,bank,arg0=1)
    for bank in range(2):add('divergent-read-'+str(bank),5,bank,arg0=16)
    for bank in range(2):add('divergent-zero-'+str(bank),4,bank,arg0=0)
    controls = [
        ('query-short',0,dict(arg0=47)), ('query-null',0,dict(arg0=48,buffer_mode=1)),
        ('info-short',7,dict(arg0=23)), ('info-null',7,dict(arg0=24,buffer_mode=1)),
        ('events-query-short',8,dict(arg0=19)),
        ('prepare-short',1,dict(arg0=51,arg1=11,arg2=0x473B8000)),
        ('prepare-zero-frames',1,dict(arg0=52,arg1=0,arg2=0x473B8000)),
        ('prepare-bad-rate',1,dict(arg0=52,arg1=11,arg2=0)),
        ('prepare-null',1,dict(arg0=52,arg1=11,arg2=0x473B8000,state_mode=1)),
        ('setter-invalid-three',3,dict(arg1=3,arg2=ONE)),
        ('setter-null',3,dict(arg1=2,arg2=ONE,state_mode=1)),
        ('process-bad-frames',4,dict(arg0=12)),
        ('process-null-output',4,dict(arg0=1,buffer_mode=1)),
        ('process-misaligned-output',4,dict(arg0=1,buffer_mode=2)),
        ('process-misaligned-state',4,dict(arg0=1,state_mode=2)),
        ('process-state-output-overlap',4,dict(arg0=1,buffer_mode=3)),
        ('read-short',5,dict(arg0=15)), ('read-null',5,dict(arg0=16,buffer_mode=1)),
        ('read-misaligned',5,dict(arg0=16,buffer_mode=2)),
        ('read-state-overlap',5,dict(arg0=16,buffer_mode=3)),
        ('events-null',9,dict(arg0=1,event_mode=1,event_count=1)),
        ('events-misaligned',9,dict(arg0=1,event_mode=2,event_count=1)),
        ('events-state-overlap',9,dict(arg0=1,event_mode=3,event_count=1)),
        ('events-output-overlap',9,dict(arg0=1,event_mode=4,event_count=1)),
        ('events-excess',9,dict(arg0=1,event_count=4097)),
        ('events-zero-with-record',9,dict(arg0=0,event_count=1)),
    ]
    for label,op,values in controls: add(label,op,**values)
    add('events-index-three',9,arg0=1,events=[(0,3,ONE)])
    add('events-late-invalid-atomic',9,arg0=2,events=[(0,2,0),(1,3,SEVEN)])
    add('events-offset-at-end',9,arg0=1,events=[(1,0,ONE)])
    add('events-descending-offset',9,arg0=2,events=[(1,0,ONE),(0,1,ONE)])
    add('completion-read-valid',5,arg0=16)
    add('release',6)
    add('released-process',4,arg0=1)
    add('released-reset',2)
    add('released-read',5,arg0=16)
    prepare('final-reprepare')
    need(len(rows)<=MAX_CASES, 'bounded finite campaign')
    return rows,labels

def encode(rows):
    need(0<len(rows)<=MAX_CASES, 'record count')
    raw=HEADER.pack(b'C156IN\0\0',1,156,len(rows),INPUT_WORDS)
    for row,data in rows:
        words=[row[k] for k in FIELDS]+[w for name,_ in ARRAYS for w in data[name]]
        need(len(words)==INPUT_WORDS and all(type(w) is int and 0<=w<=0xFFFFFFFF for w in words),'exact u32 wire')
        raw+=struct.pack('<270I',*words)
    return raw

def wire_controls(raw):
    def mutate(offset,value):
        data=bytearray(raw);struct.pack_into('<I',data,offset,value);return bytes(data)
    return [('wrong-magic',b'C072IN\0\0'+raw[8:]),('wrong-profile',mutate(12,1)),
            ('wrong-stride',mutate(20,269)),('zero-count',mutate(16,0)),
            ('reserved',mutate(24+11*4,1)),('instance-two',mutate(24+13*4,2)),
            ('bad-guard',mutate(24+14*4,0)),('truncated',raw[:-1]),('extra-byte',raw+b'\0')]

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('output_root');args=parser.parse_args()
    root=Path(args.output_root);root.mkdir()
    rows,labels=construct();raw=encode(rows)
    with (root/'fixture.bin').open('xb') as f:f.write(raw)
    manifest={'schema':'C156-finite-F03-fixture-v1','records':len(rows),'labels':labels,
              'fixture_sha256':hashlib.sha256(raw).hexdigest(),'fixture_bytes':len(raw),
              'expected_stdout_bytes':24+len(rows)*OUTPUT_WORDS*4,
              'source_sha256':'3a1c6ad74a80588810a73864745d1c2cd46901f5c60272af92c2ba1583c1ecb8',
              'language_revision':'a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8','native_execution':False}
    with (root/'fixture.json').open('x',encoding='utf8') as f:json.dump(manifest,f,indent=2)
