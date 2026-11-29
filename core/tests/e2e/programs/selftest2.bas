1 'ｼﾞｺﾁｪｯｸ: NG ﾉ ﾊﾞﾝｺﾞｳ ﾊ selftest.rs ﾆ ｺﾝｷｮ
10 CLS:CLV
50 IF ABS(-5)<>5 ?"NG 18"
51 IF SIN(30)<>128 OR SIN(90)<>256 OR SIN(-30)<>-128 ?"NG 19"
52 IF COS(0)<>256 OR COS(180)<>-256 ?"NG 20"
53 IF LEN("ABC")<>3 OR ASC("A")<>65 ?"NG 21"
54 POKE #800,123:IF PEEK(#800)<>123 OR [0]<>123 ?"NG 22"
55 LET [1],1,2,3:LET A,5:IF [1]+[2]*10+[3]*100+A*1000<>5321 ?"NG 23"
56 [5]=7:[6]=8:IF [5]*[6]<>56 ?"NG 24"
57 CLV:IF A+[5]<>0 ?"NG 25"
58 A=9:CLEAR:IF A<>0 ?"NG 26"
59 SRND 1:R=RND(10):IF R<0 OR R>9 ?"NG 27"
60 ?"H:";HEX$(255);" B:";BIN$(5);" D:";DEC$(7,3);" C:";CHR$(65)
70 ?"SELFTEST2 OK"
