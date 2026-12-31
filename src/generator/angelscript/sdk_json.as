// SPDX-License-Identifier: Apache-2.0
// Embedded in the SDK profile. Strings are UTF-8 bytes in scriptstdstring.
class Node {
    string Kind;
    string Text;
    array<Node@> Values;
    array<string> Keys;

    Node@ Get(const string &in Key) const {
        for (uint I = 0; I < Keys.length(); ++I)
            if (Keys[I] == Key) return Values[I];
        return null;
    }
}

interface RowSink {
    bool Accept(Node@ Row, Reader@ R, uint Index);
}

class Reader {
    file Input;
    uint Unread = 0;
    uint Offset = 0;
    string Error;
    string Source;
    uint Pos = 0;
    uint Remaining = 0;

    bool Fail(const string &in Path, const string &in Reason) {
        if (Error == "") Error = Path + ": " + Reason;
        return false;
    }

    // Keep token offsets stable across refills. Discard consumed bytes only
    // between values, never in the middle of a quoted string or number.
    bool Refill() {
        if (Unread == 0) return false;
        uint Count = Unread < 65536 ? Unread : 65536;
        string Chunk = Input.readString(Count);
        if (Chunk.length() != Count) return Fail("JSON", "short read");
        Source += Chunk;
        Unread -= Count;
        return true;
    }

    uint Peek() {
        if (Pos == Source.length() && !Refill()) return 256;
        return Source[Pos];
    }

    void Space() {
        do {
            while (Pos < Source.length()) {
                uint C = Source[Pos];
                if (C != 32 && C != 9 && C != 10 && C != 13) return;
                ++Pos;
            }
        } while (Refill());
    }

    bool Take(uint C) {
        if (Peek() != C) return false;
        ++Pos;
        return true;
    }

    bool Hex(uint &out Code) {
        Code = 0;
        for (uint I = 0; I < 4; ++I) {
            uint C = Peek();
            if (C >= 48 && C <= 57) Code = Code * 16 + C - 48;
            else if (C >= 65 && C <= 70) Code = Code * 16 + C - 55;
            else if (C >= 97 && C <= 102) Code = Code * 16 + C - 87;
            else return false;
            ++Pos;
        }
        return true;
    }

    bool Escape(string &out S) {
        uint C = Peek();
        if (C == 256) return false;
        ++Pos;
        if (C == 34 || C == 92 || C == 47) S += Source.substr(Pos - 1, 1);
        else if (C == 98) { S.resize(1); S[0] = 8; }
        else if (C == 102) { S.resize(1); S[0] = 12; }
        else if (C == 110) S += "\n";
        else if (C == 114) S += "\r";
        else if (C == 116) S += "\t";
        else if (C == 117) {
            uint U;
            if (!Hex(U)) return false;
            if (U >= 0xD800 && U <= 0xDBFF) {
                uint Low;
                if (!Take(92) || !Take(117) || !Hex(Low) || Low < 0xDC00 || Low > 0xDFFF) return false;
                U = 65536 + (U - 0xD800) * 1024 + Low - 0xDC00;
            } else if (U >= 0xDC00 && U <= 0xDFFF) return false;
            uint N = U < 128 ? 1 : (U < 2048 ? 2 : (U < 65536 ? 3 : 4));
            uint Start = S.length();
            S.resize(Start + N);
            for (uint B = N - 1; B > 0; --B) {
                S[Start + B] = uint8(128 | (U & 63));
                U >>= 6;
            }
            S[Start] = uint8(U | (N == 1 ? 0 : (N == 2 ? 192 : (N == 3 ? 224 : 240))));
        } else return false;
        return true;
    }

    bool Quoted(string &out S) {
        if (!Take(34)) return false;
        uint Start = Pos;
        while (Pos < Source.length() || Refill()) {
            uint Lead = Source[Pos];
            if (Lead < 32) return false;
            if (Lead == 34 || Lead == 92) {
                S += Source.substr(Start, Pos - Start);
                ++Pos;
                if (Lead == 34) return true;
                string Escaped;
                if (!Escape(Escaped)) return false;
                S += Escaped;
                Start = Pos;
            } else if (Lead < 128) ++Pos;
            else {
                if (Lead < 194 || Lead > 244) return false;
                ++Pos;
                // Exclude overlong encodings, surrogate code points and values above U+10FFFF.
                if ((Lead == 224 && Peek() < 160) || (Lead == 237 && Peek() >= 160) ||
                    (Lead == 240 && Peek() < 144) || (Lead == 244 && Peek() >= 144)) return false;
                uint Count = Lead < 224 ? 1 : (Lead < 240 ? 2 : 3);
                for (uint I = 0; I < Count; ++I) {
                    if (Peek() < 128 || Peek() > 191) return false;
                    ++Pos;
                }
            }
        }
        return false;
    }

    bool Digits() {
        uint Start = Pos;
        while (Peek() >= 48 && Peek() <= 57) ++Pos;
        return Pos != Start;
    }

    bool Number() {
        Take(45);
        if (!Take(48) && !Digits()) return false;
        if (Take(46) && !Digits()) return false;
        if (Take(69) || Take(101)) {
            if (!Take(43)) Take(45);
            if (!Digits()) return false;
        }
        return true;
    }

    // Cache direct field nodes across rows. Nested containers remain row-local.
    array<Node@> Fields;

    bool Rows(Node@ N, RowSink@ Sink) {
        Space();
        if (Remaining == 0 || !Take(91)) return false;
        --Remaining;
        N.Kind = "array";
        Space();
        if (Take(93)) return true;
        uint Index = 0;
        Node Row;
        do {
            if (Pos >= 65536) {
                Source = Source.substr(Pos);
                Offset += Pos;
                Pos = 0;
            }
            Row.Keys.resize(0);
            Row.Values.resize(0);
            if (!Value(Row, 2, null, true) || !Sink.Accept(Row, this, Index++)) return false;
            Space();
        } while (Take(44));
        Fields.resize(0);
        return Take(93);
    }

    bool Value(Node@ N, uint Depth, RowSink@ Sink = null, bool InRow = false) {
        if (Depth > 64 || Remaining == 0) return false;
        --Remaining;
        Space();
        if (Peek() == 34) {
            N.Kind = "string";
            return Quoted(N.Text);
        }
        if (Peek() == 123 || Peek() == 91) {
            bool Object = Peek() == 123;
            uint End = Object ? 125 : 93;
            N.Kind = Object ? "object" : "array";
            ++Pos;
            Space();
            if (Take(End)) return true;
            do {
                if (Object) {
                    Space();
                    string Key;
                    if (N.Keys.length() >= 4096 || !Quoted(Key) || N.Get(Key) !is null) return false;
                    Space();
                    if (!Take(58)) return false;
                    N.Keys.insertLast(Key);
                }
                Node@ Child;
                if (Depth == 2 && Object && InRow) {
                    uint I = N.Values.length();
                    if (I == Fields.length()) Fields.insertLast(Node());
                    @Child = Fields[I];
                    Child.Values.resize(0);
                    Child.Keys.resize(0);
                    Child.Text = "";
                } else @Child = Node();
                if (Sink !is null && Object && N.Keys[N.Keys.length()-1] == "rows") {
                    if (!Rows(Child, Sink)) return false;
                } else if (!Value(Child, Depth + 1)) return false;
                N.Values.insertLast(Child);
                Space();
            } while (Take(44));
            return Take(End);
        }
        uint Start = Pos;
        if (Source.length() - Pos < 5 && Unread > 0 && !Refill()) return false;
        if (Source.substr(Pos, 4) == "null") { Pos += 4; N.Kind = "null"; return true; }
        if (Source.substr(Pos, 4) == "true") { Pos += 4; N.Kind = "true"; return true; }
        if (Source.substr(Pos, 5) == "false") { Pos += 5; N.Kind = "false"; return true; }
        if (!Number()) return false;
        N.Kind = "number";
        N.Text = Source.substr(Start, Pos - Start);
        return true;
    }

    Node@ Open(const string &in Path, RowSink@ Sink = null) {
        if (Input.open(Path, "r") < 0) { Fail(Path, "cannot open"); return null; }
        int Size = Input.getSize();
        if (Size < 0 || Size > 67108864) {
            Input.close();
            Fail(Path, "invalid file size");
            return null;
        }
        Unread = uint(Size);
        Offset = 0;
        Pos = 0;
        Remaining = 1000000;
        Node@ Root = Node();
        bool Ok = Value(Root, 0, Sink);
        Space();
        Input.close();
        Ok = Ok && Unread == 0 && Pos == Source.length() && Root.Kind == "object";
        Source = "";
        if (!Ok) { Fail(Path, "invalid JSON or limit exceeded at byte " + (Offset + Pos)); return null; }
        return Root;
    }

    bool Text(Node@ N, string &out S) {
        if (N is null || N.Kind != "string") return false;
        S = N.Text;
        return true;
    }

    bool Boolean(Node@ N, bool &out V) {
        string S;
        if (!Text(N, S) || (S != "true" && S != "false")) return false;
        V = S == "true";
        return true;
    }

    bool Integer(Node@ N, uint Bits, bool Signed, uint64 &out V) {
        string S;
        if (!Text(N, S) || S.length() == 0) return false;
        bool Negative = S[0] == 45;
        if (Negative && (!Signed || S.length() < 2)) return false;
        // Index keys use the canonical decimal bytes emitted by ConfigForge.
        if (S.length() > 1 && S[Negative ? 1 : 0] == 48) return false;
        uint64 Max = Bits == 32 ? uint64(0xffffffff) : ~uint64(0);
        if (Signed) Max = (Max >> 1) + (Negative ? 1 : 0);
        V = 0;
        for (uint I = Negative ? 1 : 0; I < S.length(); ++I) {
            if (S[I] < 48 || S[I] > 57) return false;
            uint D = S[I] - 48;
            if (V > (Max - D) / 10) return false;
            V = V * 10 + D;
        }
        if (Negative) V = ~V + 1;
        return true;
    }

    bool Float(Node@ N, double &out V, bool Component = false) {
        if (N is null || N.Kind != (Component ? "number" : "string")) return false;
        // Number validation must not disturb the file cursor during row decoding.
        Reader Token;
        Token.Source = N.Text;
        if (!Token.Number() || Token.Pos != N.Text.length()) return false;
        uint Bytes;
        V = parseFloat(N.Text, Bytes);
        return Bytes == N.Text.length() && V - V == 0;
    }
}

// The SDK dictionary enumerates all keys during cycle detection. Keep only
// scalar links here and compare typed keys against the original rows.
class Positions {
    array<uint> Heads;
    array<uint> Next;
    array<uint> Hashes;
    array<uint> Values;

    uint First(uint H) const {
        return Heads.length() == 0 ? 0 : Heads[H % Heads.length()];
    }

    // Links are one-based. scriptarray needs explicit geometric growth.
    void Append(uint H, uint Value) {
        if (Values.length() == Heads.length()) {
            uint Size = Heads.length() == 0 ? 16 : 2 * Heads.length();
            Next.reserve(Size);
            Hashes.reserve(Size);
            Values.reserve(Size);
            Heads.resize(0);
            Heads.resize(Size);
            for (uint I = 0; I < Values.length(); ++I) {
                uint Slot = Hashes[I] % Size;
                Next[I] = Heads[Slot];
                Heads[Slot] = I + 1;
            }
        }
        uint Slot = H % Heads.length();
        Next.insertLast(Heads[Slot]);
        Hashes.insertLast(H);
        Values.insertLast(Value);
        Heads[Slot] = Values.length();
    }
}

uint Mix(uint H, uint64 Key) {
    H = (H ^ uint(Key >> 32)) * 16777619;
    return (H ^ uint(Key)) * 16777619;
}

uint Mix(uint H, const string &in Key) {
    H = (H ^ Key.length()) * 16777619;
    for (uint I = 0; I < Key.length(); ++I) H = (H ^ uint(Key[I])) * 16777619;
    return H;
}
