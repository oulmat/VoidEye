"""Focused negative tests for embedded shader reflection. No DXC or device needed."""
import struct
import unittest
from shaders import OUT, reflect


def mutate(data, find, mutate_operand, new_value):
    words=list(struct.unpack(f"<{len(data)//4}I",data))
    index=5
    while index<len(words):
        count=words[index]>>16
        op=words[index]&65535
        args=words[index+1:index+count]
        if find(op,args):
            words[index+1+mutate_operand]=new_value
            return struct.pack(f"<{len(words)}I",*words)
        index+=count
    raise AssertionError("fixture instruction not found")


class ReflectionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ps=(OUT/"classic.ps.spv").read_bytes()
    def test_bad_span_fails(self):
        # Nonzero final b2 offset must never round-trip as another field layout.
        b=mutate(self.ps,lambda op,a: op==72 and len(a)==4 and a[1:]==[5,35,53280],3,53264)
        with self.assertRaisesRegex(ValueError,"offsets"): reflect(b,"classic","ps")
    def test_wrong_descriptor_set_fails(self):
        b=mutate(self.ps,lambda op,a:op==71 and len(a)==3 and a[1:]==[34,0],2,1)
        with self.assertRaisesRegex(ValueError,"set/binding"): reflect(b,"classic","ps")
    def test_wrong_origin_rejected(self):
        b=mutate(self.ps,lambda op,a:op==16 and len(a)==2 and a[1]==7,1,8)
        with self.assertRaisesRegex(ValueError,"OriginUpperLeft"): reflect(b,"classic","ps")
    def test_swapping_fragment_for_vertex_fails(self):
        with self.assertRaisesRegex(ValueError,"entry"):reflect(self.ps,"classic","vs")
    def test_partial_bytes_rejected(self):
        with self.assertRaisesRegex(ValueError,"truncated"): reflect(self.ps[:-1],"classic","ps")


if __name__=="__main__": unittest.main()
