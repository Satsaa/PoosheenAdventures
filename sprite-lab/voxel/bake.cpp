// CPU voxel bake. World axes are right, south and up.
// PNGs are straight alpha, prelit, with an empty border for atlas padding.
#include <png.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstdint>
using namespace std;

using Byte = uint8_t;
enum Material : Byte {
    Empty, Fur, Cream, Tabby, Pink, Ink, Gleam, Scarf, Trim,
    Gold, Bronze, Wood, Honey, Shade, Grain, Inside
};
// Five stops per material. Shadows turn violet, highlights turn warm.
constexpr unsigned ramps[][5] = {
    {},
    {0x665260,0x89737a,0xac9892,0xcebbb0,0xead8c5},
    {0x937679,0xc3a69c,0xe8cdb5,0xffe6c6,0xfff0d7},
    {0x332332,0x47313b,0x60454c,0x76565b,0x94706c},
    {0x753947,0xa6585d,0xc67470,0xe89282,0xffb594},
    {0x231928,0x281a27,0x301f2a,0x35222a,0x402835},
    {0xffeed9,0xffeed9,0xffeed9,0xfffcdd,0xffffef},
    {0x122b35,0x184747,0x23645c,0x399382,0x69c7aa},
    {0x223843,0x3e746c,0x5ca78c,0x8dd6a1,0xc9efb2},
    {0x813913,0xc16c1b,0xf1a127,0xffce56,0xfff09d},
    {0x4c2630,0x803618,0xab591b,0xe38322,0xffb838},
    {0x4a2031,0x6a2b21,0x9b4422,0xbf612a,0xe09240},
    {0x622930,0x8e361b,0xb5521d,0xda7922,0xf6ad45},
    {0x28182a,0x371c2a,0x4e2326,0x6a3324,0x823e1f},
    {0x501e29,0x69241e,0x883419,0xad4f1f,0xcd6c2b},
    {0x211628,0x2c1825,0x361c2a,0x4d2530,0x673031}
};

inline double sq(double x) {return x*x;}
bool oval(double x,double y,double z, double a,double b,double c) {
    return sq(x/a)+sq(y/b)+sq(z/c)<=1;
}
bool block(double x,double y,double z, double a,double b,double c,double bevel=0) {
    x=abs(x)-a; y=abs(y)-b; z=abs(z)-c;
    return max({x,y,z})<=0 && x+y<=-bevel && x+z<=-bevel && y+z<=-bevel;
}
// Hand-shaped solid cross sections. Surface markings occupy voxels too.
Material cat(double x,double y,double z) {
    const double u=abs(x), v=z-y;
    Material m=Empty;
    // Rising, striped tail behind the body.
    if(x>12) {
        for(int i=0;i<20;i++) {
            double t=i/19.;
            if(oval(x-(13+28*t-5*t*t), y+4, z-(7+6*t*t),5,4,5))
                m=(i>=18 || (i>=13 && i<=14) || i==10)?Tabby:Fur;
        }
    }
    const double torso=sq(x/27)+sq(y/16)+sq((z-21)/19);
    const double face=sq(x/25)+sq(y/14)+sq((z-36)/16);
    const double earWidth=10-.45*(z-38);
    bool ear=z>36 && z<57 && abs(u-16-.2*(z-38))<earWidth && abs(y+5)<.76*earWidth;
    if(ear) {
        m=(z<53 && y>-5 && abs(u-16-.2*(z-38))<earWidth-2.6)?Pink:Fur;
    }
    if(torso<=1 || face<=1) {
        m=Fur;
        if(y>0 && sq(x/12)+sq((v-6)/9)<1) m=Cream;
        if(u>21 && ((v>8 && v<11) || (v>14 && v<17)) && y<8) m=Tabby;
        if(u<9 && (u<2 || abs(u-7)<1.9) && v>48+(u<2?0:2)) m=Tabby;
        if(y>0 && v>25 && v<44) {
            if(sq((u-15)/4)+sq((v-30)/1.7)<1) m=Pink;
            if(sq((u-10)/3)+sq((v-35)/3.45)<1)
                m=(sq(x-round(x/10)*10+.7)+sq(v-36)<.85)?Gleam:Ink;
            if(u<=6.1 && abs(v-31.7+1.9*sin(u*.53))<1.17) m=Ink;
        }
    }
    if (u>18 && u<33 && abs(y-9)<1 && (abs(v-31-.21*(u-21))<1 || abs(v-28+.21*(u-21))<1)) m=Ink;
    // Scarf with folded triangular front and a brass pin.
    double edge=26.5-.05*x;
    double bib=19-.045*x-max(0.,10-.83*abs(x+2));
    if(sq(x/24.2)+sq(y/17)<1 && z<edge+4.3 && z>bib+4) {
        m=Scarf;
        if(z>edge+2.7 || (z<bib+5.25 && bib<18)) m=Trim;
    }
    if (oval(x+10.5,y-16,z-27.5,4.1,2.4,4.1)) {
        m=Gold;
        if (sq(x+10.5)+sq(v-10)<2.9) m=Bronze;
    }
    if(oval(u-17,y-13.75,z-20,5.4,4.7,6.9)) {
        m=Fur;
        if(v<2 && abs(abs(u-17)-1.9)<.6) m=Tabby;
    }
    if(oval(u-12,y-8,z-5,7.7,6,5)) {
        m=Fur;
        if(v<-8 && abs(abs(u-12)-2.4)<.65) m=Tabby;
    }
    return m;
}

// The same hollow lid rotates about a brass hinge on the back of the box.
Material chest(double x,double y,double z,double cs,double sn) {
    const double u=abs(x);
    Material m=Empty;
    auto planks=[&](double v,double width,int panel) {
        double f=v-floor(v/width)*width;
        double grain=f+.48*sin(x*.31+panel)+.4*sin(x*.12);
        if(f<1.) return Shade;
        if(grain<2 && abs(x+10*sin(panel*6.2))<13) return Grain;
        if(abs(grain-4.3)<.57 && abs(x-10*sin(panel*4.2))<8) return Grain;
        return panel%2 ? Honey:Wood;
    };
    if(block(x,y,z-12,34,13,11,1)) {
        if(u<30.5 && abs(y)<10 && z>3) m=z>4 ? Empty:Inside;
        else if(y<-9 && y>-11 && u<31) m=fmod(z,5)<1 ? Inside:Shade;
        else m=planks(z-3,6,int(z/6));
    }
    if(block(x,y,z-2.5,35,13.7,2,1)) m=Shade;
    if(abs(y)>12 && block(x,y,z-12,35,14,11,1.25) && abs(u-26)<3.15) m=Bronze;
    if(abs(y)>12 && block(x,y,z-12,35,14.7,11,1.35) && abs(u-26)<2.35) m=Gold;
    if(block(x,y,z-21,36,14.6,1.8,.85) && (u>=30 || abs(y)>=11)) m=Gold;
    if(block(x,y,z-19.5,36,14.6,.65,.6) && (u>=30 || abs(y)>=11)) m=Bronze;
    if(block(x,y,z-2.4,36,14.3,1,.6) && u>21) m=Gold;
    if(oval(u-26,y-14.65,z-8,1.25,1.1,1.25)) m=Bronze;
    double a=(y+13)*cs+(z-23)*sn-13;
    double b=-(y+13)*sn+(z-23)*cs;
    if(u<34.5 && abs(a)<=13.5 && b>=0 && abs(a)*.5+b<=14.5 && b<=11.3) {
        if(b>3.1 || u>30 || abs(a)>10)
            m=planks(a+13.5,6.75,int((a+13.5)/6.75));
        else m=Empty;
        if(b>=3.1 && b<=4 && u<30 && abs(a)<=10) {
            m=fmod(a+10,5)<1?Shade:Wood;
            if(u>21 && u<25) m=Bronze;
            if(abs(u-23)<=1 && abs(abs(a)-6)<=1) m=Gold;
        }
        if(b<1 && m) m=Bronze;
    }
    if((b>3 || abs(a)>10) && b>=0 && abs(a)<14.4 && b<=12.6 && abs(a)*.5+b<=16 && abs(u-26)<3.2)
        m=abs(u-26)<2.3?Gold:Bronze;
    if(block(x,a,b-1.6,35.8,14.2,1.6,.65) && (u>=30 || abs(a)>=9.5)) m=Gold;
    if(abs(u-20)<3.15 && block(x-(x>0?20:-20),y+13,z-23,3.2,2.4,2.4,1)) m=Bronze;
    if(abs(u-20)<2 && block(x-(x>0?20:-20),y+13,z-23,2,2.6,2.6,.9)) m=Gold;
    if(block(x,y-14,z-18,6.5,2,5.8,2)) m=Shade;
    if(block(x,y-15,z-18,5.6,2,5,1.35)) {
        m=Gold;
        if(y>16.5 && (sq(x)+sq(z-19)<4 || (u<1.1 && z<19 && z>15))) m=Ink;
    }
    if (m==Gold) {
        double flash=x+y*.7-z*.6;
        if(abs(flash+26.)<1.6 || abs(flash+30.)<.48 || abs(flash-12.)<.6)
            m=Gleam;
    }
    return m;
}

constexpr int S=2, W=96, N=S*W;
using Row=array<Byte,N>;
using Grid=array<Row,N>;
static array<Grid,N> volume;
constexpr int X0=46*S;
struct Hit {int y,z; Material m;};
using Frame=array<array<Hit,N>,N>;
static Frame frame;
bool filled(int x,int y,int z) {
    return unsigned(x)<N && unsigned(y)<N && unsigned(z)<N && volume[z][y][x];
}
void sculpt(bool hero,double angle) {
    frame={};
    const int base=hero?70*S:67*S;
    const double cs=cos(angle),sn=sin(angle);
    for(int iz=0;iz<62*S;iz++) for(int iy=8*S;iy<70*S;iy++) for(int ix=0;ix<N;ix++){
        double x=(ix+.5)/S-(hero?44:48),y=(iy+.5)/S-46,z=(iz+.5)/S;
        Material m=hero ? cat(x,y,z) : chest(x,y,z,cs,sn);
        volume[iz][iy][ix]=m;
        int j=base+iy-X0-iz;
        if(m && unsigned(j)<N) frame[j][ix]={iy,iz,m};
    }
}

// Density gradient provides a smoothed normal for chunky curved surfaces.
// Ray occlusion against neighboring voxels casts shadows under the chin,
// inside the empty chest and under its projecting hardware.
int shade(int x, Hit p) {
    int y=p.y,z=p.z;
    double nx=0,ny=0,nz=0;
    for(int k=-3;k<=3;k++) for(int j=-3;j<=3;j++) for(int i=-3;i<=3;i++)
        if(i*i+j*j+k*k<=12 && filled(x+i,y+j,z+k)) {nx-=i;ny-=j;nz-=k;}
    double length=max(.1,sqrt(nx*nx+ny*ny+nz*nz));
    double light=(-.52*nx+.29*ny+.8*nz)/length;
    bool shadow=false;
    for(int i=4;i<55;i+=2) if(filled(x-i*2/3,y+i/3,z+i)) {shadow=true;break;}
    double value=1.6+light*2.85-(shadow?1.2:0);
    if(p.m==Gold) {
        double spec=(-.33*nx+.53*ny+.78*nz)/length;
        if(spec>.93 && !shadow) value=4;
        if(spec<.48) value-=.9;
    }
    return clamp(int(round(value)),0,4);
}
void writeFrame(const char *file) {
    unsigned char rgba[W][W][4]={};
    for(int j=1;j<W-1;j++) for(int i=1;i<W-1;i++) {
        int x=i*S,v=j*S;
        auto hit=frame[v][x];
        bool edge=false;
        for(auto [du,dv]:{pair{S,0},pair{-S,0},pair{0,S},pair{0,-S}}) {
            auto around=frame[v+dv][x+du];
            if(around.m && (!hit.m || around.z-hit.z>5*S)) edge=true;
        }
        if(!hit.m && !edge) continue;
        unsigned c=edge ? 0x301e2a : ramps[hit.m][shade(x,hit)];
        auto out=rgba[j][i];
        out[0]=c>>16;out[1]=c>>8;out[2]=c;out[3]=255;
    }
    png_image img{};
    img.version=PNG_IMAGE_VERSION;img.width=W;img.height=W;img.format=PNG_FORMAT_RGBA;
    if(!png_image_write_to_file(&img,file,0,rgba,0,nullptr)) {puts(img.message);exit(1);}
}
int main() {
    auto begin=chrono::steady_clock::now();
    sculpt(true,0);writeFrame("cat.png");
    sculpt(false,0);writeFrame("chest.png");
    sculpt(false,1.26);writeFrame("open.png");
    printf("Three sprites in %.1f ms\n",chrono::duration<double,milli>(chrono::steady_clock::now()-begin).count());
}
