#define _GNU_SOURCE
#include <dlfcn.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <errno.h>
#include <stdbool.h>
static bool allowed(const struct sockaddr *a){
 if(!a)return false;
 if(a->sa_family==AF_INET)return (ntohl(((const struct sockaddr_in*)a)->sin_addr.s_addr)>>24)==127;
 if(a->sa_family==AF_INET6)return IN6_IS_ADDR_LOOPBACK(&((const struct sockaddr_in6*)a)->sin6_addr);
 return a->sa_family==AF_UNIX;
}
int connect(int fd,const struct sockaddr*a,socklen_t n){int(*real)(int,const struct sockaddr*,socklen_t)=dlsym(RTLD_NEXT,"connect");if(!allowed(a)){errno=ENETUNREACH;return -1;}return real(fd,a,n);}
ssize_t sendto(int fd,const void*b,size_t n,int flags,const struct sockaddr*a,socklen_t al){ssize_t(*real)(int,const void*,size_t,int,const struct sockaddr*,socklen_t)=dlsym(RTLD_NEXT,"sendto");if(a&&!allowed(a)){errno=ENETUNREACH;return -1;}return real(fd,b,n,flags,a,al);}
