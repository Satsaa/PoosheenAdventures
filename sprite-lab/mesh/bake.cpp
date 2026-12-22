// Mesh bake proof of concept. East, south, up are +x, +y, +z.
// Compile with a C++17 compiler and libpng. See README.md.
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>
#include <png.h>
using namespace std;

constexpr double PI=M_PI;
struct V {
    double x,y,z;
    V operator+(V b) const { return {x+b.x,y+b.y,z+b.z}; }
    V operator-(V b) const { return {x-b.x,y-b.y,z-b.z}; }
    V operator*(double k) const { return {x*k,y*k,z*k}; }
    double dot(V b) const { return x*b.x+y*b.y+z*b.z; }
    V unit() const { return *this*(1/sqrt(max(1.e-24,dot(*this)))); }
    V cross(V b) const { return {y*b.z-b.y*z,z*b.x-b.z*x,x*b.y-y*b.x}; }
};
V color(int n) { return {float((n>>16)&255),float((n>>8)&255),float(n&255)}; }
V rotate(V p,double angle) {
    double c=cos(angle),s=sin(angle);
    return {p.x,p.y*c-p.z*s,p.z*c+p.y*s};
}

enum Finish { Matte,Fur,Gold,Eye,Wood,Face };
struct Mat {
    int rgb;
    Finish finish=Matte;
};
struct Vertex { V p,n; };
struct Triangle { Vertex a,b,c; Mat m; };
vector<Triangle> triangles;
V hinge{0,-17,27};
double lid=0;

template<typename Surface>
void patch(Mat m, int cols, int rows, Surface f) {
    vector<Vertex> strip(cols+1);
    auto point=[&](double u,double v) {
        double e=1.e-5;
        auto n=(f(u+e,v)-f(u-e,v)).cross(f(u,v+e)-f(u,v-e)).unit();
        return Vertex{hinge+rotate(f(u,v)-hinge,lid),rotate(n,lid)};
    };
    for(int j=0;j<=rows;++j){
        Vertex last{},above{};
        for(int i=0;i<=cols;++i) {
            Vertex cur=point(double(i)/cols,double(j)/rows);
            if(i && j) {
                triangles.push_back({above,strip[i],cur,m});
                triangles.push_back({above,cur,last,m});
            }
            above=strip[i]; strip[i]=cur; last=cur;
        }
    }
}

void ball(Mat m,V c,V r,int n=36) {
    patch(m,n,n/2,[&](double u,double v){
        double a=2*PI*u,b=PI*(v-.5);
        return c+V{r.x*cos(a)*cos(b),r.y*sin(a)*cos(b),r.z*sin(b)};
    });
}

void tube(Mat m,V a,V b,double r) {
    V n=(b-a).unit(), left=n.cross({0,1,0}).unit(),up=n.cross(left);
    patch(m,16,1,[&](double u,double v){
        return a+(b-a)*v+(left*cos(2*PI*u)+up*sin(2*PI*u))*r;
    });
    for(V p:{a,b}) ball(m,p,{r,r,r},16);
}

// Chamfered boxes are six regular grids wrapped over the faces of a
// smaller box. The corner radius is part of the actual geometry.
void block(Mat m,V c,V r,double round=.55) {
    round=min({round,r.x-.01,r.y-.01,r.z-.01});
    auto clampToCore=[&](double a,double b) { return clamp(a,round-b,b-round); };
    for(int s:{-1,1}) for(int axis=0;axis<3;++axis) {
        patch(m,16,16,[&](double u,double v) {
            double a=sin((u-.5)*PI),b=sin((v-.5)*PI);
            V q=axis==0 ? V{s*r.x,a*r.y,b*r.z}:axis==1 ? V{a*r.x,s*r.y,b*r.z}:V{a*r.x,b*r.y,s*r.z};
            V p={clampToCore(q.x,r.x),clampToCore(q.y,r.y),clampToCore(q.z,r.z)};
            return c+p+(q-p).unit()*round;
        });
    }
}
const Mat brass{0xecaa3a,Gold}, metal{0xd68530,Gold}, fur{0xc9bbb7,Fur},
          paw{0xeaded2,Fur}, stripe{0x604958}, ink{0x321f33}, white{0xfff9e3},
          scarf{0x3c9b8c},leather{0x653125},rim{0xffda73,Gold};
const V face{0,1,49},radii{27,20,20};
V headPoint(double x,double angle,double lift) {
    double r=sqrt(1-x*x/(radii.x*radii.x))*(20+lift);
    return face+V{x,r*cos(angle),r*sin(angle)};
}

void cat() {
    // The scarf wraps a full torso. Three short stripes are painted by
    // the head material so that they follow the crown between the ears.
    ball(fur,{0,0,24},{25,18,23});
    ball(paw,{0,7,21},{18,13,16});
    for(int s:{-1,1}) {
        double k=s;
        ball(fur,{12*k,11,5},{8.5,9,5.5});
        ball(paw,{12*k,15,4},{7,6,4});
        patch(fur,36,16,[=](double u,double v) {
            double a=2*PI*u,r=12*(1-v)+.7;
            return V{k*(17+5*v)+r*cos(a),-4+r*.82*sin(a),52+22*v};
        });
        ball(fur,{22*k,-4,74},{.8,.8,.8});
        patch({0xd07278},15,10,[=](double u,double v){
            double a=(u-.5)*1.10,r=12*(1-v)+1.55;
            return V{k*(17+5*v)+r*sin(a),-4+r*.82*cos(a),53+21*v};
        });
        // Segment the tail at rings, with a continuous curved centreline.
        if(s>0) {
            auto axis=[](double t) { return V{17+23*sin(t*1.83),-7-1*t,12+22*t*t}; };
            for(int j=0;j<7;j++) {
                patch(j%2 ? fur : stripe,24,8,[=](double u,double v) {
                    double t=(j+v)/7,a=u*2*PI;
                    V normal=V{0,1,0}.cross(axis(t+.01)-axis(t-.01)).unit();
                    return axis(t)+(normal*cos(a)+V{0,1,0}*sin(a))*(5-.6*t);
                });
            }
            ball(stripe,axis(1),{4.4,4.4,4.4});
        }
    }
    ball({0xcebfba,Face},face,radii,80);
    for(int s:{-1,1}) {
        double k=s;
        V eye=headPoint(k*10.2,.51,.5);
        ball({0x382536,Eye},eye,{3.2,2.4,3.8});
        ball(white,eye+V{-.85,1.30,2.20},{.94,.94,.94},18);
        for(int j=0;j<2;j++) {
            V root=headPoint(k*20.8,.45-j*.26,.55);
            tube(ink,root,root+V{11.7*k,2.0,3.9-6.7*j},1);
        }
        for(int j=0;j<7;j++) {
            auto p=[k](double t){ return headPoint(k*t*5,.44-.109*sin(PI*t),.55); };
            tube(ink,p(j/7.),p((j+1)/7.),.9);
        }
    }
    ball(ink,headPoint(0,.465,.52),{1.45,1.25,1.1},20);
    patch(scarf,72,16,[](double u,double v) {
        double a=2*PI*u,drop=sin(a)>0 ? max(0.,1-abs(cos(a)+.045)*1.6)*11 : 0.;
        return V{23.8*cos(a),(20+2.6*sin(v*PI*.75))*sin(a),38-8*v-v*drop+cos(a)*1.3};
    });
    ball(brass,{-10,21,32},{4.25,3.75,4.25});
    ball(metal,{-10,23.95,33.3},{2.5,1.35,2.5});
    ball(rim,{-10.5,24.6,34.65},{1.35,1.1,1.2});
    for(int s:{-1,1}) ball(fur,{s*17.,14,22},{6,6.6,8});
}

void chest(bool opened) {
    // Hollow box with raised stiles, three planks and a low lining.
    block(leather,{0,0,3},{35,17,3},1.2);
    block({0x351b30},{0,0,6},{34,16,1});
    for(int s:{-1,1}) {
        block(leather,{s*33.,0,14},{2,17,13},1);
        block(leather,{0,s*15.,14},{35,2,13},.8);
        for(int j=0;j<3;j++)
            block({j==1?0xae5526:0xbe682f,Wood},{0,s*16.5,7.3+j*6.6},{34,1,3.23},.65);
        block(metal,{s*32.,0,26},{3,17.9,1.25});
        for(int j:{-1,1}) {
            block(metal,{s*27.,j*17.6,14},{3.6,.95,13});
            block(brass,{s*27.,j*18.3,14},{2.95,.55,13});
            for(double z:{8.,20.}) ball(metal,{s*27.,j*19.,z},{1.28,1.13,1.28},16);
        }
        block(brass,{0,s*16.,26},{35.5,2.6,1.45},.8);
    }
    block(metal,{0,0,2.8},{35.5,18.3,1.65},.6);
    // Rotate every part of the lid about the same back hinge.
    lid=opened?1.550:0.;
    auto arch=[](Mat m,double x0,double x1,double lo,double hi,double lift) {
        patch(m,1,20,[=](double u,double v) {
            double a=lo+(hi-lo)*v;
            return V{x0+(x1-x0)*u,(17.5+lift)*sin(a),27+(15.5+lift)*cos(a)};
        });
    };
    arch(leather,-35,35,-PI/2,PI/2,0);
    for(int j=-3;j<=3;j++) arch({j%2?0xc25f22:0xd77932,Wood},-35,35,
        (j-.48)*PI/7,(j+.48)*PI/7,.6);
    for(int s:{-1,1}) {
        arch(metal,s*27.-3.8,s*27.+3.8,-PI/2,PI/2,1.7);
        arch(brass,s*27.-3.1,s*27.+3.1,-PI/2,PI/2,2.05);
        for(double a:{-.8,.2,1.08}) ball(metal,{s*27.,19.5*sin(a),27+17.6*cos(a)},{1.2,1.2,1.2});
        patch(leather,32,1,[=](double u,double v){
            double a=(u-.5)*PI;
            return V{35.*s,18.1*v*sin(a),27+16.1*v*cos(a)};
        });
    }
    block(leather,{0,0,27.7},{35,18,.9});
    for(int k=-1;k<=1;++k)
        block({k?0x8e3d25:0x752d23,Wood},{0,10.*k,26.8},{31,4.75,.7});
    for(int s:{-1,1}) {
        block(metal,{s*14.,-16.5,26.5},{3.6,1.66,1.8});
        block(brass,{s*14.,-16.5,26.5},{2.5,1.85,1.99});
    }
    for(int s:{-1,1}) {
        block(metal,{0,s*16.,26.8},{35,1.15,1});
        block(brass,{s*27.,0,26.7},{1.65,16,1.3});
    }
    lid=0;
    block(leather,{0,18,20},{7.8,1.2,6.8},1.2);
    block(brass,{0,19.5,20},{6.7,1.1,6.35},1.1);
    ball(ink,{0,20.55,21.8},{2.26,.4,2.25});
    block(ink,{0,20.68,18.45},{1.06,.4,2.13});
}
constexpr int S=5,N=96*S;
const V camera={0,.8,.6},right={1,0,0},down={0,.6,-.8},sun=V{-.55,.5,.9}.unit();
const V shine=(sun+camera).unit();
struct Fragment { double depth=-999; V p,n; Mat m; };
struct View {
    V east,south,view;
    double x,y;
    vector<Fragment> pixels;
    View(V i,V j,V k,double ox,double oy):east(i),south(j),view(k),x(ox),y(oy),pixels(N*N) {}
    V project(V a) const { return {(east.dot(a)+x)*S,(south.dot(a)+y)*S,view.dot(a)}; }
    void render() {
        for(auto& t:triangles) {
            V a=project(t.a.p),b=project(t.b.p),c=project(t.c.p),e=b-a,f=c-a;
            double det=e.x*f.y-e.y*f.x;
            if(abs(det)<1.e-10) continue;
            for(int j=max(0,int(min({a.y,b.y,c.y})));j<=min(N-1,int(max({a.y,b.y,c.y})));j++)
            for(int i=max(0,int(min({a.x,b.x,c.x})));i<=min(N-1,int(max({a.x,b.x,c.x})));i++){
                double dx=i+.5-a.x,dy=j+.5-a.y;
                double u=(dx*f.y-dy*f.x)/det,v=(e.x*dy-e.y*dx)/det,h=1-u-v;
                if(min({u,v,h})< -1.e-9) continue;
                Fragment& p=pixels[j*N+i];
                double z=a.z+u*e.z+v*f.z;
                if(z<=p.depth) continue;
                V n=(t.a.n*h+t.b.n*u+t.c.n*v).unit();
                p={z,t.a.p*h+t.b.p*u+t.c.p*v,n.dot(view)<0?n*(-1):n,t.m};
            }
        }
    }
};
V lit(Fragment f,const View& lamp,double occlusion) {
    V p=f.p,n=f.n,base=color(f.m.rgb);
    if(f.m.finish==Face) {
        double x=abs(p.x),angle=atan2(p.z-face.z,p.y-face.y);
        if(angle>=1.06+abs(x)*.013 && angle<1.98 && (x<1.85 || abs(x-6.75)<1.70))
            base=color(0x634954);
        double blush=pow((x-16.2)/4.3,2)+pow((angle-.29)/.125,2);
        if(blush<1) base=base*.39+color(0xf38985)*.61;
    }
    if(f.m.finish==Wood) {
        double a=p.z+.45*p.y+.45*sin(.25*p.x+.17*p.z)+.4*sin(.33*p.x+.44*p.y);
        base=base*(.995+.04*cos(a*3.2)-.08*(cos(a*5.)>.91));
    }
    V q=lamp.project(p+n*.3);
    double shadow=0;
    for(int y=-4;y<=4;y+=2) for(int x=-4;x<=4;x+=2) {
        int i=int(q.x)+x,j=int(q.y)+y;
        if(i>=0 && j>=0 && i<N && j<N && lamp.pixels[j*N+i].depth>q.z+.65) shadow+=1./25;
    }
    double direct=max(0.,n.dot(sun))*(1-.83*shadow);
    bool gloss=f.m.finish==Gold || f.m.finish==Eye;
    double spec=gloss?pow(max(0.,n.dot(shine)),14)*.72:0;
    if(f.m.finish==Gold) {
        spec+=pow(max(0.,n.z),12)*.28+.47*max(0.,cos(n.z*11.4+1.6));
    }
    double warm=.58+.18*n.z+.38*direct;
    V result=base*(warm-occlusion*.28)+V{1,1,1}*8+V{18,3,-12}*direct;
    result=result+V{1,.96,.85}*(spec*130*(1-shadow));
    double edge=pow(1-n.dot(camera),2.);
    return result*(1-edge*.36)+V{68,49,32}*(edge*max(0.,n.z));
}

void bake(string name,int cx,int cy) {
    auto begin=chrono::steady_clock::now();
    triangles.clear();
    if(name=="cat") cat(); else chest(name=="open");
    View scene(right,down,camera,cx,cy);
    auto side=V{0,0,1}.cross(sun).unit();
    View light(side,sun.cross(side),sun,48,30);
    scene.render();light.render();
    vector<unsigned char> data(96*96*4);
    for(int j=0;j<96;j++) for(int i=0;i<96;i++){
        V sum{};int coverage=0;
        for(int iy=0;iy<S;iy++) for(int ix=0;ix<S;ix++) {
            int x=i*S+ix,y=j*S+iy;
            auto& f=scene.pixels[y*N+x];
            bool line=false;
            double occ=0;
            for(int a=-1;a<=1;a++) for(int b=-1;b<=1;b++) if(a || b){
                int dx=a&&b?a*4:a*6,dy=a&&b?b*4:b*6;
                auto depth=[&](int k) {
                    int u=x+dx*k,v=y+dy*k;
                    return (u<0 || v<0 || u>=N || v>=N)?-999.:scene.pixels[v*N+u].depth;
                };
                if(depth(1)>f.depth+6.)line=true;
                occ+=clamp((depth(2)-f.depth-1)/5.,0.,1.)/8;
            }
            if(f.depth<-900 && !line) continue;
            sum=sum+(line?color(0x382334):lit(f,light,occ));
            ++coverage;
        }
        if(!coverage) continue;
        V rgb=sum*(1./coverage);
        int k=(j*96+i)*4;
        for(double c:{rgb.x,rgb.y,rgb.z}) data[k++]=clamp(lround(c),0L,255L);
        data[k]=round(coverage*255./(S*S));
    }
    png_image out{};
    out.version=PNG_IMAGE_VERSION;out.width=96;out.height=96;out.format=PNG_FORMAT_RGBA;
    if(!png_image_write_to_file(&out,(name+".png").c_str(),0,data.data(),0,nullptr)){
        fprintf(stderr,"%s\n",out.message);
        exit(1);
    }
    printf("%s %zu triangles %.1f ms\n",name.c_str(),triangles.size(),
        chrono::duration<double,milli>(chrono::steady_clock::now()-begin).count());
}
int main() {
    bake("cat",43,72);
    bake("chest",48,68);
    bake("open",48,68);
}
