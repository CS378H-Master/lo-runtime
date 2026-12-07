break memory.lo:10
run
set var value = 8
set var flag = 1
set var c.count = 10
x/1dw ((char*)c + 16)
print *(int*)((char*)c + 16)
print flag
set var $rax = 42
print $rax
continue
